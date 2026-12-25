#!/bin/sh
# Twelve different 2000x1500 photos, all cut from one (coffee.png, CC0 by Rachel Michetti).
cd "$(dirname "$0")" && mkdir -p photos
i=1
for flip in "" ",hflip" ",vflip"; do
	for at in 0:0 150:0 0:70 150:70; do
		ffmpeg -v error -y -i coffee.png -vf "crop=440:330:$at$flip,scale=2000:1500:flags=lanczos,noise=alls=6" -q:v 3 photos/$i.jpg
		i=$((i + 1))
	done
done
