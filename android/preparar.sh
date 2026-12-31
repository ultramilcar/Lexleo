#!/usr/bin/env bash
# Deja en app/src/main/jniLibs el núcleo de LexLeo y el motor PDFium para cada arquitectura pedida.
set -euo pipefail
cd "$(dirname "$0")"
raiz=$(cd .. && pwd)
ndk=${ANDROID_NDK_LATEST_HOME:-${ANDROID_NDK_HOME:?falta el NDK}}
bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
lib="$raiz/android/app/src/main/jniLibs"
rm -rf "$lib"
for abi in "$@"; do
  case $abi in
    arm64-v8a) t=aarch64-linux-android ;;
    x86_64) t=x86_64-linux-android ;;
    *) echo "arquitectura desconocida: $abi"; exit 1 ;;
  esac
  mkdir -p "$lib/$abi"
  v=$(echo "CARGO_TARGET_${t}_LINKER" | tr 'a-z-' 'A-Z_')
  env "$v=$bin/${t}30-clang" RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-soname,liblexleo.so" \
    cargo build --manifest-path "$raiz/Cargo.toml" --release -p puente --target "$t"
  cp "$raiz/target/$t/release/liblexleo.so" "$lib/$abi/"
  tmp=$(mktemp -d)
  if [ "$abi" = arm64-v8a ]; then
    pip download -q pypdfium2==5.16.1 --no-deps --only-binary=:all: --platform android_23_arm64_v8a -d "$tmp"
    unzip -qo "$tmp"/*.whl -d "$tmp"
    echo "c19071b328e003f2b2128e4502aec715a46f79aff2d2fd9a4ffa12486202d9b5  $tmp/pypdfium2_raw/libpdfium.so" | sha256sum -c -
    cp "$tmp/pypdfium2_raw/libpdfium.so" "$lib/$abi/"
  else
    # Solo para el teléfono virtual de pruebas; nunca se entrega.
    curl -fsSL "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-android-x64.tgz" | tar -xz -C "$tmp"
    cp "$tmp/lib/libpdfium.so" "$lib/$abi/"
  fi
  rm -rf "$tmp"
done
ls -la "$lib"/*
