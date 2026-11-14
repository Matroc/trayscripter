// The tray's own notifications, posted in-process so macOS attributes them to
// Trayscripter.app — its icon, its alert style, a banner rather than only the
// Notification Center — instead of to the script host that `osascript` posts
// from. A click on the notification opens its `href`.

#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>

@interface TrayNotifyDelegate : NSObject <UNUserNotificationCenterDelegate>
@end

// `UNUserNotificationCenter` holds its delegate weakly, so this must outlive
// the process's notifications.
static TrayNotifyDelegate *gDelegate = nil;

// 0 while the system has not answered, 1 when it allows notifications, 2 when
// it does not. `gAuthorizationAsked` is signalled once the answer is known, so
// a notification posted early waits for the person's decision instead of being
// refused as unauthorised. `gAnswered` separates "the system said no" from
// "the system never spoke".
static int gAuthorization = 0;
static bool gAnswered = false;
static bool gQuietWarningLogged = false;

// macOS keeps the delivery style per app: a notification arrives as a banner
// only when the app's style is Banners or Alerts. A style of None with the
// Notification Center enabled is "quiet delivery", which no app can override —
// the log says so, because "it only appears in Notification Center" is
// otherwise indistinguishable from a delivery bug.
static void warn_if_delivered_quietly(UNNotificationSettings *settings) {
    if (gQuietWarningLogged || settings.alertStyle != UNAlertStyleNone) {
        return;
    }
    if (settings.notificationCenterSetting != UNNotificationSettingEnabled) {
        return;
    }
    gQuietWarningLogged = true;
    NSLog(@"trayscripter: macOS is set to deliver this app's notifications "
          "quietly (Notification Center only); choose Banners under System "
          "Settings → Notifications → Trayscripter");
}
static dispatch_semaphore_t gAuthorizationAsked = nil;

// The notification center only knows an app that LaunchServices has seen;
// a copy executed straight from its `Contents/MacOS` directory — or from a
// Nix store path — is not registered, and the permission request then goes
// unanswered (no prompt, and no entry in System Settings).
static void trayscripter_notify_register(void) {
    NSBundle *bundle = [NSBundle mainBundle];
    NSString *path = bundle.bundlePath;
    if (path == nil) {
        return;
    }
    // The bundle may be reached through a symlink (`result/…`); the system
    // registers the real store path.
    path = [path stringByResolvingSymlinksInPath];
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSString *tool = @"/System/Library/Frameworks/CoreServices.framework/Frameworks/"
                          "LaunchServices.framework/Support/lsregister";
        if (![[NSFileManager defaultManager] isExecutableFileAtPath:tool]) {
            return;
        }
        NSTask *task = [[NSTask alloc] init];
        task.executableURL = [NSURL fileURLWithPath:tool];
        task.arguments = @[@"-f", path];
        task.standardOutput = [NSFileHandle fileHandleWithNullDevice];
        task.standardError = [NSFileHandle fileHandleWithNullDevice];
        NSError *error = nil;
        if ([task launchAndReturnError:&error]) {
            // The permission request must not race the registration.
            [task waitUntilExit];
        } else {
            NSLog(@"trayscripter: cannot register the app with LaunchServices: %@", error);
        }
    });
}

@implementation TrayNotifyDelegate

- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       didReceiveNotificationResponse:(UNNotificationResponse *)response
                withCompletionHandler:(void (^)(void))completionHandler {
    NSString *href = response.notification.request.content.userInfo[@"href"];
    if ([href isKindOfClass:[NSString class]] && href.length > 0) {
        NSURL *url = [NSURL URLWithString:href];
        if (url != nil) {
            [[NSWorkspace sharedWorkspace] openURL:url];
        }
    }
    completionHandler();
}

// An app that is frontmost otherwise suppresses its own banners.
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completionHandler {
    NSLog(@"trayscripter: notification while frontmost; presenting a banner");
    completionHandler(UNNotificationPresentationOptionBanner |
                      UNNotificationPresentationOptionList |
                      UNNotificationPresentationOptionSound);
}

@end

// Installs the delegate and asks for permission. Called while the app starts,
// because a response to a notification is only delivered to a delegate that was
// in place before the notification was posted.
void trayscripter_notify_prepare(void) {
    if ([NSBundle mainBundle].bundleIdentifier == nil) {
        return;
    }
    UNUserNotificationCenter *center = [UNUserNotificationCenter currentNotificationCenter];
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        trayscripter_notify_register();
        gAuthorizationAsked = dispatch_semaphore_create(0);
        gDelegate = [TrayNotifyDelegate new];
        center.delegate = gDelegate;
        [center requestAuthorizationWithOptions:(UNAuthorizationOptionAlert |
                                                 UNAuthorizationOptionSound)
                              completionHandler:^(BOOL granted, NSError *error) {
            // An error from the request itself is not a denial by the person:
            // the system did not consider the app (it was not started by
            // LaunchServices, or its bundle is unknown), which leaves the
            // status undetermined and returns UNErrorCode 1.
            if (granted) {
                gAuthorization = 1;
            } else if (error != nil) {
                gAuthorization = 0;
            } else {
                gAuthorization = 2;
            }
            gAnswered = true;
            if (error != nil) {
                NSLog(@"trayscripter: notification authorization failed: %@", error);
            } else {
                NSLog(@"trayscripter: notifications %@", granted ? @"allowed" : @"not allowed");
            }
            // The status names the reason: 0 not determined, 1 denied,
            // 2 authorized, 3 provisional, 4 ephemeral.
            [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
                NSLog(@"trayscripter: notification status %ld, alert style %ld, "
                      "notification center %ld",
                      (long)settings.authorizationStatus,
                      (long)settings.alertStyle,
                      (long)settings.notificationCenterSetting);
                warn_if_delivered_quietly(settings);
            }];
            dispatch_semaphore_signal(gAuthorizationAsked);
        }];
    });
}

// Returns 0 when the notification center accepted the notification, -2 when
// the process has no bundle to post from (the caller falls back to a script
// host), -3 when the system does not allow this app's notifications (the caller
// reports it and falls back), and 1 when the center refused it for another
// reason.
int trayscripter_notify(const char *title, const char *body, const char *subtitle,
                        const char *href, int silent) {
    if ([NSBundle mainBundle].bundleIdentifier == nil) {
        return -2;
    }
    trayscripter_notify_prepare();
    // The person's answer to the permission prompt decides whether a post is
    // allowed at all; wait for it rather than posting into a refusal.
    dispatch_semaphore_wait(gAuthorizationAsked,
                            dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC));
    if (!gAnswered || gAuthorization == 0) {
        return -4;
    }
    if (gAuthorization != 1) {
        return -3;
    }
    UNUserNotificationCenter *center = [UNUserNotificationCenter currentNotificationCenter];
    // The style can be changed while the app runs, so it is read per post.
    [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
        warn_if_delivered_quietly(settings);
    }];

    UNMutableNotificationContent *content = [UNMutableNotificationContent new];
    content.title = [NSString stringWithUTF8String:title];
    content.body = [NSString stringWithUTF8String:body];
    if (subtitle != NULL) {
        content.subtitle = [NSString stringWithUTF8String:subtitle];
    }
    if (!silent) {
        content.sound = [UNNotificationSound defaultSound];
    }
    if (href != NULL) {
        content.userInfo = @{@"href": [NSString stringWithUTF8String:href]};
    }
    UNNotificationRequest *request = [UNNotificationRequest
        requestWithIdentifier:[NSUUID UUID].UUIDString
                      content:content
                      trigger:nil];
    __block int failure = 0;
    dispatch_semaphore_t added = dispatch_semaphore_create(0);
    [center addNotificationRequest:request
           withCompletionHandler:^(NSError *error) {
        if (error != nil) {
            NSLog(@"trayscripter: cannot show a notification: %@", error);
            failure = 1;
        }
        dispatch_semaphore_signal(added);
    }];
    dispatch_semaphore_wait(added, dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC));
    return failure;
}
