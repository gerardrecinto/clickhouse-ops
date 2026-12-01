FROM rust:1 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
COPY --from=build /src/target/release/ingester /usr/local/bin/ingester
EXPOSE 9100
ENTRYPOINT ["ingester"]
