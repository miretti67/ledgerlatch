const toggle = document.querySelector(".menu");
const nav = document.querySelector("nav");
function menu(open) {
  nav.classList.toggle("open", open);
  toggle.setAttribute("aria-expanded", String(open));
}
toggle.onclick = () => menu(!nav.classList.contains("open"));
document.addEventListener("click", (event) => {
  if (!toggle.contains(event.target)) menu(false);
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && nav.classList.contains("open")) {
    menu(false);
    toggle.focus();
  }
});
