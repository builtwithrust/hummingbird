// Apply saved theme before paint to avoid a dark→light flash.
(function () {
  try {
    var pref = localStorage.getItem("hummingbird.uiTheme") || "dark";
    var resolved = pref;
    if (pref === "system") {
      resolved = window.matchMedia("(prefers-color-scheme: light)").matches
        ? "light"
        : "dark";
    }
    if (resolved !== "light" && resolved !== "dark") resolved = "dark";
    document.documentElement.setAttribute("data-theme", resolved);
  } catch (_) {}
})();
