const get = selector => document.querySelector(selector);
const ua = navigator.userAgent;
const platform = navigator.userAgentData?.platform || navigator.platform || "";
const mobile = /Android|iPhone|iPad|iPod/.test(ua) || navigator.userAgentData?.mobile ||
  (/Mac/.test(platform) && navigator.maxTouchPoints > 1);
const os = mobile ? null : /Win/.test(platform) ? "win" : /Mac/.test(platform) ? "mac" :
  /Linux/.test(platform) && !/CrOS|arm|aarch64/i.test(platform + ua) ? "linux" : null;
if (os) {
  const link = get('[data-os="'+os+'"]');
  const button = get("#primary");
  button.href = link.href;
  button.download = "";
  button.replaceChildren(...link.cloneNode(true).childNodes);
  get("#hint").textContent = link.previousElementSibling.textContent + " · Unsigned test build";
  get("#other").hidden = false;
} else if (mobile) get("#hint").textContent = "Desktop app · Open this page on a computer";
document.querySelectorAll(".modes button").forEach(button => {
  button.onclick = () => {
    get('.modes [aria-pressed="true"]').setAttribute("aria-pressed","false");
    button.setAttribute("aria-pressed","true");
    get("#preview").src = "assets/"+button.dataset.src+".png";
    get("#preview").alt = button.dataset.alt;
  };
});
