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

// Map only contract states. A passed deadline alone never means a refund was paid.
function paymentStatus(state, deadline) {
  if (state === "Open" && deadline != null && Math.floor(Date.now() / 1000) > Number(deadline))
    return "Delivery deadline passed · device time";
  return (
    {
      Open: "Payment secured",
      Proven: "Proof matches agreement",
      Released: "Payment released",
      Refunded: "Payment returned",
      Disputed: "Dispute open",
      Resolved: "Dispute settled",
      Milestones: "Multiple milestones",
    }[state] || String(state)
  );
}
function receiptEvent(kind) {
  return (
    {
      Proof: "Delivery proof received",
      Checkpoint: "Progress recorded",
      Dispute: "Dispute opened",
      Resolution: "Referee decision",
      Timeout: "Default split applied",
    }[kind] || String(kind)
  );
}
