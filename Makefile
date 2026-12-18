.PHONY: app-dev ffmpeg test captura

# Abre o app em modo desenvolvimento (precisa do ffmpeg embutido, veja `make ffmpeg`).
app-dev:
	pnpm install --frozen-lockfile
	pnpm tauri dev

# Baixa o ffmpeg estático usado como sidecar do Tauri.
ffmpeg:
	scripts/baixar-ffmpeg.sh

test:
	cd src-tauri && cargo test
	pnpm build

# Regera docs/captura.png (Chromium + IPC simulado, com dados de exemplo).
captura:
	node scripts/captura.mjs
