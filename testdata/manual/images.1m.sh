#!/bin/sh
# The first line is the menu-bar item; the rows below show the three picture
# forms a plugin can write: an SVG file, a symbol, and a raster file.
printf ':chart-line: Images | tooltip="Every picture form on one menu"\n'
printf -- '---\n'
# No title: a picture on its own spans the row, so the chart is drawn across
# the icon column and the text column together.
printf '| image=assets/line-chart.svg width=300 height=110 bash=true terminal=false\n'
printf 'Symbol | sfimage=thermometer.high sfcolor=#e05555 bash=true terminal=false\n'
printf 'Raster | image=assets/dot.png bash=true terminal=false\n'
