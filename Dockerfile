FROM rust:alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src
COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM scratch
COPY --from=builder /build/target/release/tfa-co2ntrol-prometheus /tfa-co2ntrol-prometheus
ENTRYPOINT ["/tfa-co2ntrol-prometheus", "--listen", "0.0.0.0:9185"]
