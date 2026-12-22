#!/usr/bin/env bash
# Dustbench: build DUST (and, with --coupled, preCICE + MBDyn) inside Ubuntu.
#
# Follows DUST's own install notes: compilers and libraries from Ubuntu's
# package source, then DUST from source. For coupled runs DUST has to be built
# with -DWITH_PRECICE=YES, which the ready-made DUST packages are not.
#
# Every step prints what it fetches and asks first. Finished steps are skipped
# when the script is run again. Sources are kept in ~/dustbench-deps.
set -euo pipefail

COUPLED=0
[[ "${1:-}" == "--coupled" ]] && COUPLED=1

SRC="$HOME/dustbench-deps"
DUST_GIT="https://public.gitlab.polimi.it/DAER/dust.git"
MBDYN_GIT="https://public.gitlab.polimi.it/DAER/mbdyn.git"
PRECICE_VERSION="2.5.0"
JOBS="$(nproc)"

say()  { printf '\n== %s\n' "$1"; }
ask()  { local a; read -r -p "$1 [y/N] " a; [[ "$a" =~ ^[Yy] ]]; }
have() { command -v "$1" >/dev/null 2>&1; }

mkdir -p "$SRC"
. /etc/os-release
echo "Ubuntu ${VERSION_ID:-?} (${VERSION_CODENAME:-?}), $JOBS processor cores, sources in $SRC"

# ---------------------------------------------------------------------------
say "Compilers and libraries (Ubuntu packages)"
PACKAGES="gcc g++ gfortran make cmake git wget liblapack-dev libblas-dev libopenblas-dev libcgns-dev libhdf5-dev python3 python3-pip"
if [[ $COUPLED == 1 ]]; then
    PACKAGES="$PACKAGES autoconf automake libtool libltdl-dev libnetcdf-dev libnetcdf-c++4-dev libsuitesparse-dev python3-dev python3-numpy swig pkg-config"
fi
echo "Packages: $PACKAGES"
if ask "Install or update these with apt (needs your password)?"; then
    sudo apt-get update
    # shellcheck disable=SC2086
    sudo apt-get install -y $PACKAGES
else
    echo "Skipped. Later steps fail if something is missing."
fi

# ---------------------------------------------------------------------------
if [[ $COUPLED == 1 ]]; then
    say "preCICE $PRECICE_VERSION (coupling library)"
    if dpkg -s libprecice2 >/dev/null 2>&1; then
        echo "Already installed."
    else
        case "${VERSION_CODENAME:-}" in
            focal|jammy|kinetic|lunar|mantic) ;;
            *) echo "preCICE $PRECICE_VERSION has no package for Ubuntu '${VERSION_CODENAME:-unknown}'. Use Ubuntu 22.04."; exit 1 ;;
        esac
        DEB="libprecice2_${PRECICE_VERSION}_${VERSION_CODENAME}.deb"
        URL="https://github.com/precice/precice/releases/download/v${PRECICE_VERSION}/${DEB}"
        echo "Package: $URL"
        echo "DUST's coupling is written for preCICE version 2; version 3 changed the interface."
        if ask "Download and install it?"; then
            wget -O "$SRC/$DEB" "$URL"
            sudo apt-get install -y "$SRC/$DEB"
        else
            echo "Skipped."
        fi
    fi

    say "pyprecice (Python bindings of preCICE, used by DUST's MBDyn adapter)"
    if python3 -c "import precice" 2>/dev/null; then
        echo "Already installed."
    elif ask "Install pyprecice for preCICE 2 with pip (for your user only)?"; then
        python3 -m pip install --user "pyprecice~=${PRECICE_VERSION}.0" || echo "pyprecice did not install; see the lines above. The other steps continue."
    else
        echo "Skipped."
    fi

    say "MBDyn, branch develop (multibody solver)"
    if have mbdyn; then
        echo "Already installed: $(command -v mbdyn)"
    else
        echo "Source: $MBDYN_GIT"
        echo "Configured as DUST's notes ask: --enable-netcdf --with-lapack --enable-python"
        if ask "Download, build and install MBDyn (this is the long step)?"; then
            [[ -d "$SRC/mbdyn" ]] || git clone --branch develop --depth 1 "$MBDYN_GIT" "$SRC/mbdyn"
            cd "$SRC/mbdyn"
            sh bootstrap.sh
            # Ubuntu has no plain "python"; MBDyn's configure looks for that name unless told
            ./configure --enable-netcdf --with-lapack --enable-python PYTHON=/usr/bin/python3
            make -j"$JOBS"
            sudo make install
            # MBDyn installs under /usr/local/mbdyn; put the program where Dustbench finds it
            sudo ln -sf /usr/local/mbdyn/bin/mbdyn /usr/local/bin/mbdyn
        else
            echo "Skipped."
        fi
    fi
fi

# ---------------------------------------------------------------------------
say "DUST"
WITH_PRECICE=NO
[[ $COUPLED == 1 ]] && WITH_PRECICE=YES
REBUILD=1
if have dust; then
    echo "DUST is already installed: $(command -v dust)"
    if [[ $COUPLED == 1 ]]; then
        echo "For coupled runs it must have been built with -DWITH_PRECICE=YES."
        ask "Build and install it again with the coupling switched on?" || REBUILD=0
    else
        REBUILD=0
    fi
fi
if [[ $REBUILD == 1 ]]; then
    echo "Source: $DUST_GIT"
    echo "Options: -DCMAKE_BUILD_TYPE=Release -DWITH_PRECICE=$WITH_PRECICE, installed to /usr/local/bin"
    if ask "Download, build and install DUST?"; then
        [[ -d "$SRC/dust" ]] || git clone --depth 1 "$DUST_GIT" "$SRC/dust"
        mkdir -p "$SRC/dust/build"
        cd "$SRC/dust/build"
        cmake -DCMAKE_BUILD_TYPE=Release -DWITH_PRECICE="$WITH_PRECICE" ../
        make -j"$JOBS"
        sudo make install
    else
        echo "Skipped."
    fi
fi

# ---------------------------------------------------------------------------
say "Result"
for program in dust_pre dust dust_post; do
    if have "$program"; then echo "  found    $program  ($(command -v "$program"))"; else echo "  MISSING  $program"; fi
done
if [[ $COUPLED == 1 ]]; then
    if have mbdyn; then echo "  found    mbdyn  ($(command -v mbdyn))"; else echo "  MISSING  mbdyn"; fi
    if python3 -c "import precice" 2>/dev/null; then echo "  found    pyprecice"; else echo "  MISSING  pyprecice"; fi
    echo
    echo "Enter these on Dustbench's Structure & coupling page, under Programs inside WSL:"
    echo "  DUST adapter folder:   $SRC/dust/utils/adapter"
    echo "  MBDyn Python folder:   /usr/local/mbdyn/libexec/mbpy"
fi
