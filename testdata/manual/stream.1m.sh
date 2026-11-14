#!/bin/sh
# <swiftbar.type>streamable</swiftbar.type>
# A streamable plugin stays alive and writes frames separated by `~~~` lines.
# A row with `stdin=` writes its value into this script's input; there is no
# terminal to type into.
frame() {
  echo ':waveform: Stream'
  echo '---'
  echo "$1 | stdin=send"
  echo '~~~'
}
frame 'First frame'
sleep 4
frame 'Second frame'
while read -r line; do
  frame "Echo: $line"
done
