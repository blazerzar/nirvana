defmodule Karma.Repo do
  use Ecto.Repo,
    otp_app: :karma,
    adapter: Ecto.Adapters.Postgres
end
