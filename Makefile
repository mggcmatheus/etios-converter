.PHONY: app-dev ffmpeg test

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
