defmodule KarmaWeb.PageController do
  use KarmaWeb, :controller

  def home(conn, _params) do
    render(conn, :home)
  end
end
