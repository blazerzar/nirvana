const THEME = "nirvana.theme";

document.documentElement.dataset.theme =
  localStorage.getItem(THEME) ?? "system";

document.addEventListener("alpine:init", () => {
  Alpine.store("theme", {
    value: document.documentElement.dataset.theme,
    set(theme) {
      this.value = theme;
      document.documentElement.dataset.theme = theme;
      localStorage.setItem(THEME, theme);
    },
  });
});
