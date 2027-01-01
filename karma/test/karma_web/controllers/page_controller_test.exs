defmodule KarmaWeb.PageControllerTest do
  use KarmaWeb.ConnCase

  test "GET /", %{conn: conn} do
    conn = get(conn, ~p"/")
    assert html_response(conn, 200) =~ "Karma"
  end
end
