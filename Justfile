test:
    cargo test --workspace

[working-directory: 'app']
dev:
    pnpm tauri dev

[working-directory: 'app']
build:
    pnpm tauri build
