FROM debian:trixie-slim

ENV LANG=C.UTF-8

ADD --chmod=644 https://download.spotify.com/debian/pubkey_5384CE82BA52C83A.asc /etc/apt/keyrings/spotify.asc
COPY --chmod=755 spotify-capsule /usr/local/bin/
# Put the launcher ahead of /usr/bin/spotify, so a plain `spotify` uses it too.
RUN ln -s spotify-capsule /usr/local/bin/spotify

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && echo "deb [signed-by=/etc/apt/keyrings/spotify.asc] https://repository.spotify.com stable non-free" > /etc/apt/sources.list.d/spotify.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends spotify-client libpulse0 \
    && printf '#!/bin/sh\necho "Open on the host: $1" | tee -a "$HOME/open-url.txt" >&2\n' > /usr/local/bin/xdg-open \
    && chmod 755 /usr/local/bin/xdg-open \
# Drop Mesa's drivers to save 190 MB instead of keeping GPU rendering.
# Spotify must run with --disable-gpu without them.
    && rm -rf /var/lib/apt/lists/* \
        /usr/lib/x86_64-linux-gnu/libLLVM* \
        /usr/lib/x86_64-linux-gnu/libgallium* \
        /usr/lib/x86_64-linux-gnu/libz3*
