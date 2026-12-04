# Builds libvmexeccapi for Linux, amd64 or arm64. The caller picks the arch via
# `docker buildx build --platform`; the official `rust` image is multi-arch, so
# the same tag resolves to the right base image on either platform.
FROM rust:1.98

# ARTIFACT_NAME must match what MAKE_TARGET produces in target/release (see Makefile).
ARG MAKE_TARGET=capi-linux-amd64
ARG ARTIFACT_NAME=libvmexeccapi.so

# wget and git already ship in the base image; only these two are new.
RUN apt-get update && apt-get install -y --no-install-recommends \
    patchelf \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

ENV CARGO_NET_GIT_FETCH_WITH_CLI=true

# `wasmer-fork` is a named build context (see Makefile: WASMER_FORK_DIR). It
# defaults to an empty directory, and is only populated for a local build with
# unreleased fork changes (`make ci-local WASMER_FORK_DIR=../wasmer-fork-private`);
# see the patch step below.
COPY . /repository/mx-vm-executor-rs
COPY --from=wasmer-fork . /repository/wasmer-fork
WORKDIR /repository/mx-vm-executor-rs

# A fork checkout handed over as the `wasmer-fork` context replaces the pinned fork, the same way
# `.cargo/my-local.toml` does on the host. The default context (Docker/empty-context) is not empty, it holds
# a .gitkeep, so the test is for the fork's `lib` folder. A host copy of that file is left out of the context.
RUN if [ -d /repository/wasmer-fork/lib ]; then \
      scripts/wasmer-fork-patch.sh /repository/wasmer-fork > .cargo/my-local.toml; \
    fi
RUN make ${MAKE_TARGET}
RUN mkdir /data && cp /repository/mx-vm-executor-rs/target/release/${ARTIFACT_NAME} /data/${ARTIFACT_NAME}
