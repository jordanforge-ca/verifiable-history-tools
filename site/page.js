// Without this script, every situation is shown, one after another.
const buttons = document.querySelectorAll("#pick button");
function show(id) {
  for (const button of buttons) {
    const on = button.dataset.show === id;
    button.setAttribute("aria-pressed", on);
    document.getElementById(button.dataset.show).hidden = !on;
  }
}
for (const button of buttons) button.addEventListener("click", () => show(button.dataset.show));
document.getElementById("pick").hidden = false;
show("current");
