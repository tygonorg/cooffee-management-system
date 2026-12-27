.PHONY: dev-backend dev-frontend test build docker-up docker-up-sqlite docker-down

# Chạy backend local (mặc định dùng SQLite: ./backend/data/dashboard.db)
dev-backend:
	cd backend && cargo run

# Chạy frontend local (Vite proxy /api -> http://localhost:8080)
dev-frontend:
	cd frontend && npm run dev

# Chạy test backend
test:
	cd backend && cargo test

# Build release cả backend và frontend
build:
	cd backend && cargo build --release
	cd frontend && npm run build

# Build & chạy full stack bằng Docker với PostgreSQL
docker-up:
	docker compose up --build

# Build & chạy full stack bằng Docker với SQLite
docker-up-sqlite:
	docker compose -f docker-compose.sqlite.yml up --build

docker-down:
	docker compose down
