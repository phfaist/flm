// Shows the result of a check for updates that the app gives the page (`window.flmUpdates`),
// and asks the app to carry out the buttons and the choice of the select box. Every text of
// the result is set as text, never read as markup.
"use strict";

(function () {
  const heading = document.getElementById("heading");
  const message = document.getElementById("message");
  const release = document.getElementById("release");
  const page = document.getElementById("page");
  const frequency = document.getElementById("frequency");
  const offer = document.getElementById("offer");
  const noOffer = document.getElementById("no-offer");
  const install = document.getElementById("install");
  const skip = document.getElementById("skip");
  const ok = document.getElementById("ok");

  // Shows the result: its texts, the link to the page of the release, when the result has
  // one, and the frequency chosen. A result that offers a release shows the buttons that
  // act on this release; any other result shows the button OK.
  function show() {
    const data = window.flmUpdates;
    heading.textContent = data.heading;
    message.textContent = data.message;
    release.hidden = data.page === null;
    if (data.page !== null) {
      page.href = data.page;
      page.textContent = data.page.replace(/^https:\/\//, "");
    }
    frequency.value = data.frequency;
    const offered = data.offered !== null;
    offer.hidden = !offered;
    noOffer.hidden = offered;
    if (offered) {
      const version = new URLSearchParams({ version: data.offered });
      install.href = "install?" + version;
      skip.href = "skip?" + version;
    }
    (offered ? install : ok).focus();
  }

  frequency.addEventListener("change", () => {
    window.location.assign("frequency?" + new URLSearchParams({ value: frequency.value }));
  });

  // The Escape key closes the window, as the button OK does.
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      window.location.assign("close");
    }
  });

  // The app calls this function when a new result arrives while the window is open.
  window.flmShowUpdates = show;
  show();
})();
