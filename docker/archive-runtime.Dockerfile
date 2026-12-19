# Emulated runtime for qualifying the extracted Linux ARM release archives.
#
# The archives are built by `cross` and declare a glibc 2.39 baseline
# (README "Install and start"), so they cannot start in the Bookworm
# (glibc 2.36) production image. Ubuntu 24.04 ships exactly glibc 2.39, so this
# image proves the archive at its documented floor. It carries only the shared
# libraries the production runtime image installs, plus the UTC time zone data
# that Debian's slim image already ships; the archive brings its own application
# files and the host downloads managed FFmpeg as usual.
FROM ubuntu:24.04

RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    ca-certificates curl tzdata \
    libssl3t64 libdrm2 libpciaccess0 libstdc++6 libvulkan1 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -r -s /bin/false ersatzrs

USER ersatzrs
