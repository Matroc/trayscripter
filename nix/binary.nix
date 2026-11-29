# Install one published artifact: the tarball a release carries, unpacked into
# `$out`. No compiler, no cargo, and no dependency tree to fetch.
#
# The tarball holds the binary beside its licence files on Linux and Windows,
# and the whole `Trayscripter.app` on macOS — the bundle is what LaunchServices
# activates, so a bare binary would not register the URL scheme.
{
  lib,
  stdenv,
  autoPatchelfHook,
  wrapGAppsHook3,
  gtk3,
  webkitgtk_4_1,
  libsoup_3,
  libxkbcommon,
  libGL,
  wayland,
  libXcursor,
  libXi,
  libXrandr,
  src,
  version,
}:
stdenv.mkDerivation {
  pname = "trayscripter";
  inherit version src;

  # The archive unpacks its files at the top level, so there is no directory to
  # descend into and nothing to build.
  sourceRoot = ".";
  dontConfigure = true;
  dontBuild = true;
  # The macOS bundle carries an ad-hoc signature, and `fixupPhase`'s strip would
  # invalidate it.
  dontStrip = true;

  installPhase =
    if stdenv.hostPlatform.isDarwin then
      ''
        mkdir -p $out/Applications $out/bin
        cp -R Trayscripter.app $out/Applications/
        ln -s $out/Applications/Trayscripter.app/Contents/MacOS/trayscripter $out/bin/trayscripter
      ''
    else
      ''
        install -Dm755 trayscripter $out/bin/trayscripter
      '';

  # The Linux artifacts are linked against Ubuntu's libraries, so their
  # interpreter and runpaths are rewritten to this store's; the wrappers add
  # what GTK and WebKit need at run time.
  nativeBuildInputs = lib.optionals stdenv.hostPlatform.isLinux [
    autoPatchelfHook
    wrapGAppsHook3
  ];
  buildInputs = lib.optionals stdenv.hostPlatform.isLinux [
    gtk3
    webkitgtk_4_1
    libsoup_3
    libxkbcommon
    libGL
    wayland
    libXcursor
    libXi
    libXrandr
  ];

  meta = {
    description = "SwiftBar/xbar/BitBar-compatible system tray app";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
    mainProgram = "trayscripter";
  };
}
