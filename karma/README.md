# Karma

Karma stores slots published from Nirvana.

## Development

Start Postgres, set up the project and run the server on
[`localhost:4000`](http://localhost:4000):

```sh
docker compose up -d --wait
mix setup
mix phx.server
```

Run the tests with `mix test` and stop Postgres with `docker compose down`.
