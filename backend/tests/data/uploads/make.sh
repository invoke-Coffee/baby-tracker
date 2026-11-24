#!/bin/sh
# Regenerates the upload fixtures. Run from this directory:
#   docker run --rm -v "$PWD":/w -w /w debian:trixie-20261104-slim sh make.sh
set -eu
apt-get update -qq >/dev/null
apt-get install -y -qq --no-install-recommends imagemagick libimage-exiftool-perl libheif-examples libheif-plugin-x265 >/dev/null
# A 600x400 photo whose pixels are stored sideways (EXIF orientation 6), with a GPS position.
convert -size 400x600 gradient:red-blue -fill white -draw "rectangle 0,0 60,60" sideways.png
convert sideways.png -quality 85 gps.jpg
exiftool -q -overwrite_original -Orientation#=6 -GPSLatitude=43.6532 -GPSLatitudeRef=N -GPSLongitude=79.3832 -GPSLongitudeRef=W -Make=Apple -Model="iPhone 15" gps.jpg
# The same as HEIC, with the EXIF (and GPS) carried over.
heif-enc -q 60 -o iphone.heic gps.jpg
convert -size 64x48 xc:green small.png
rm sideways.png
# A minimal valid PDF, and a polyglot (PDF header, HTML body).
cat > ok.pdf <<'PDF'
%PDF-1.4
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >> endobj
trailer << /Root 1 0 R >>
%%EOF
PDF
printf '%%PDF-1.4\n<html><body><script>alert(document.cookie)</script></body></html>\n%%%%EOF\n' > polyglot.pdf
exiftool -s -GPSLatitude -Orientation gps.jpg iphone.heic || true
