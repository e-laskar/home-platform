FROM node:26-trixie-slim AS dashboard
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-trixie AS programs
WORKDIR /src
COPY . .
RUN cargo build --locked --release -p server

FROM debian:trixie-slim
RUN useradd --system --uid 1000 --home-dir /data home-platform \
    && mkdir /data && chown home-platform /data
COPY --from=programs /src/target/release/server /usr/local/bin/server
COPY --from=programs /src/target/release/zigbee /usr/local/lib/home-platform/integrations/zigbee
COPY crates/integrations/zigbee/zigbee.permissions.json /usr/local/lib/home-platform/integrations/
COPY --from=programs /src/target/release/simulated /usr/local/lib/home-platform/demo/simulated
COPY --from=dashboard /web/build /usr/local/share/home-platform/web
ENV HOME_PLATFORM_ADDR=0.0.0.0:8080 \
    HOME_PLATFORM_WEB=/usr/local/share/home-platform/web \
    HOME_PLATFORM_DB=/data/home-platform.db \
    HOME_PLATFORM_INTEGRATIONS=/usr/local/lib/home-platform/integrations
USER home-platform
WORKDIR /data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["server"]
