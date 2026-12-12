# syntax=docker/dockerfile:1
#
# 极致轻量化部署:多阶段构建 + scratch 基础镜像
#   - 构建阶段:rust:alpine (原生 musl 静态链接,无 glibc 依赖)
#   - 运行阶段:scratch,仅含静态二进制 + CA 证书,拉取体积约 1.8 MB
#
# 不修改任何项目源码,也不额外编译任何辅助程序。
#
# 构建:
#   docker build -t icp-beian-api:latest .
# 运行:
#   docker run -d --name icp-beian -p 8080:8080 icp-beian-api:latest

ARG RUST_VERSION=1.99

# ────────────────────────────────────────────────────────────────
# 构建阶段:静态 musl 二进制
# ────────────────────────────────────────────────────────────────
FROM rust:${RUST_VERSION}-alpine AS builder

WORKDIR /build
ENV CARGO_TERM_COLOR=never

# 依赖预编译层(仅源码变化时才会重新编译依赖)
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src \
    && echo 'fn main() {}' > src/main.rs \
    && echo '' > src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

# 真实源码
COPY src ./src
RUN touch src/main.rs src/lib.rs \
    && cargo build --release --locked \
    && strip target/release/icp_beian_api \
    && ! ldd target/release/icp_beian_api 2>&1 | grep -q 'libc\.so'

# ────────────────────────────────────────────────────────────────
# 运行阶段:scratch,零 shell / 零包管理器 / 零 libc
# ────────────────────────────────────────────────────────────────
FROM scratch

# rustls 需要 CA 证书才能校验 beian.miit.gov.cn 的 HTTPS 证书
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=builder /build/target/release/icp_beian_api /app/icp_beian_api

ENV RUST_LOG=info

EXPOSE 8080

# 非 root 运行(nobody:nogroup,scratch 中无需 /etc/passwd)
USER 65534:65534

ENTRYPOINT ["/app/icp_beian_api"]
CMD ["serve"]
