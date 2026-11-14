#!/bin/sh
# Sets an ephemeral plugin that lives for 15 seconds, so the guide can watch it
# appear and expire. Run it by hand: `./ephemeral-life.sh`.
trayscripter --url 'trayscripter://setephemeralplugin?name=life&content=echo%20Alive&exitafter=15'
