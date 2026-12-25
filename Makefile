include .env
export

dev:	
	cargo watch -q -c -x run
test:	
	cargo watch -x test
build:	
	cargo build --release

db-migrate:
	sea-orm-cli migrate up

db-generate: 
	sea-orm-cli generate entity -o ./src/entities --entity-format dense --with-serde both

db-migrate-down:
	sea-orm-cli migrate down

db-unseed:
	psql "$(DATABASE_URL)" -c "DELETE FROM surveys WHERE year = EXTRACT(YEAR FROM now());"

format: 
	cargo fmt --all