FROM debian:latest

ENV LANG=en_US.UTF-8
ARG CAPSULE_USERNAME
ENV CAPSULE_USERNAME=$CAPSULE_USERNAME

RUN apt-get update && apt-get install -y --no-install-recommends \
    locales \
    sudo \
    curl \
    alsa-utils \
    pulseaudio \
    git \
    unzip \
    tmux \
    vim \
    bash \
    && sed -i '/en_US.UTF-8/s/^# //g' /etc/locale.gen \
    && dpkg-reconfigure --frontend=noninteractive locales \
    && update-locale LANG=en_US.UTF-8

RUN apt-get install --reinstall -y ca-certificates

# Build Emacs before the tools below, so a change to them reuses this step.
ARG EMACS_VERSION=31.1
ARG EMACS_SHA256=1da5790d9580c81932b5bf700633114468da7b3412d69faa767daebf974f4586
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc make pkg-config xz-utils \
    libasound2-dev libdbus-1-dev libgccjit-14-dev libgnutls28-dev \
    libncurses-dev libsqlite3-dev libsystemd-dev libtree-sitter-dev \
    libxml2-dev zlib1g-dev \
    && curl -fsSL "https://ftp.gnu.org/gnu/emacs/emacs-$EMACS_VERSION.tar.xz" -o /tmp/emacs.tar.xz \
    && echo "$EMACS_SHA256  /tmp/emacs.tar.xz" | sha256sum -c - \
    && tar -xJf /tmp/emacs.tar.xz -C /tmp \
    && cd "/tmp/emacs-$EMACS_VERSION" \
    && ./configure --without-x --with-native-compilation --with-tree-sitter --with-sqlite3 \
    && make -j"$(nproc)" \
    && make install \
    && rm -rf /tmp/emacs*

RUN apt-get update && apt-get install -y --no-install-recommends \
    cmake g++ just meson mold patch sccache \
    clang clangd libclang-dev gdb \
    gcc-mingw-w64-x86-64-win32 osslsigncode \
    libfontconfig-dev libjack-dev libudev-dev libwayland-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libxkbcommon-dev libxkbcommon-x11-0 \
    glslc libsdl3-dev libvulkan-dev spirv-headers vulkan-validationlayers \
    brotli fzf fzy jq lazygit less lnav ripgrep silversearcher-ag tree vifm vivid wget zip \
    ffmpeg pavucontrol sxiv \
    gpgv pass \
    iproute2 openssh-client rclone sqlite3 \
    x11-xserver-utils xclip xdg-utils \
    python3 python3-venv \
    cmatrix

RUN echo "$CAPSULE_USERNAME ALL=(ALL) NOPASSWD: ALL" >> /etc/sudoers
