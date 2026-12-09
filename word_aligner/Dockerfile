# The aligner job (JOB.md): PyTorch training and inference + pairing-pack-build.
# Build with word_aligner/build-image.sh, which stages the context this file expects.
#
#   docker run --rm --gpus all --user $(id -u):$(id -g) -v /path/to/d43multi:/model:ro -v $PWD/job:/job \
#       pairing-aligner-job /job
#
# The base model is mounted, not baked in: it is 1.1 GB and the job checks its
# sha256 against the request anyway.

ARG CUDA=12.4.1

# pairing-pack-build is plain Rust (no GPU code), built on the stock toolchain image
# (rust-toolchain.toml pins the version, which rustup installs).
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY rust-toolchain.toml clippy.toml ./
COPY mise mise
COPY canon canon
COPY recipe recipe
COPY pairing-pack pairing-pack
RUN cargo build --release -p pairing-pack-gen --bin pairing-pack-build

FROM nvidia/cuda:${CUDA}-runtime-ubuntu22.04
RUN apt-get update && apt-get install -y --no-install-recommends python3 python3-pip \
    && rm -rf /var/lib/apt/lists/*
COPY word_aligner/requirements.txt /job-src/requirements.txt
# torch pinned to a CUDA 12.4 build, matching the base image: an unpinned
# install takes PyPI's newest wheel, built for CUDA 13, which needs a newer
# driver than many GPU hosts have.
RUN pip3 install --no-cache-dir torch==2.5.1 --index-url https://download.pytorch.org/whl/cu124 \
 && pip3 install --no-cache-dir -r /job-src/requirements.txt
COPY --from=build /src/target/release/pairing-pack-build /usr/local/bin/
COPY word_aligner/align_train.py word_aligner/align_apply.py word_aligner/run_job.py word_aligner/JOB.md /job-src/
# The recipe packs a pack's MACULA source ids are read from and checked against.
COPY recipe-packs /job-src/recipe
ARG GIT_SHA=unknown
ENV TRAINER_GIT_SHA=${GIT_SHA} PAIRING_PACK_GIT_SHA=${GIT_SHA} \
    BASE_DIR=/model RECIPE_DIR=/job-src/recipe PYTHONUNBUFFERED=1 HOME=/tmp
ENTRYPOINT ["python3", "-I", "/job-src/run_job.py"]
