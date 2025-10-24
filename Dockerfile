# Etapa 1: construir el binario en una imagen con Rust
FROM rust:latest AS builder

# Establece el directorio de trabajo dentro del contenedor
WORKDIR /app

# Copiamos los archivos de configuración primero para aprovechar la caché de Docker
COPY Cargo.toml Cargo.lock ./

# Creamos un dummy src/main.rs para que se descarguen las dependencias sin copiar todo el código
RUN mkdir src && echo "fn main() {}" > src/main.rs

# Descargamos dependencias
RUN cargo build --release || true

# Ahora copiamos el código fuente real
COPY . .

# Compilamos el binario final
RUN cargo build --release

# Etapa 2: imagen final más pequeña
FROM debian:bookworm-slim

# Instalar dependencias mínimas necesarias (por ejemplo, para SSL)
RUN apt-get update && apt-get install -y libssl-dev ca-certificates && rm -rf /var/lib/apt/lists/*

# Crear un directorio de trabajo
WORKDIR /app

# Copiamos el binario desde la imagen anterior
COPY --from=builder /app/target/release/btw_bot /app/btw_bot

# Variable de entorno (puedes definir tu token aquí o desde el contenedor)
ENV RUST_LOG=info

# Comando para ejecutar el bot
CMD ["./btw_bot"]
