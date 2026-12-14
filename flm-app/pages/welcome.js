// Makes one card per starter document of the list that the app gives the page
// (`window.flmWelcome`), and asks the app for the menu of the documents opened last. Every
// text of the list is set as text, never read as markup.
"use strict";

(function () {
  const data = window.flmWelcome || { starters: [] };

  // A card: a link to the app's request for a new document from `starter`, with a small
  // sheet and the starter's name. The sheet shows the starter's thumbnail, a picture of the
  // rendered document, or, for a starter that has none, the lines of a page.
  function card(starter) {
    const link = document.createElement("a");
    link.className = "card";
    link.href = "new?" + new URLSearchParams({ starter: starter.id });
    const sheet = document.createElement("span");
    sheet.className = "sheet";
    if (starter.thumbnail) {
      const picture = document.createElement("img");
      picture.src = starter.thumbnail;
      picture.alt = "";
      sheet.append(picture);
    } else {
      sheet.classList.add("plain");
    }
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = starter.name;
    link.append(sheet, name);
    return link;
  }

  const builtIn = document.getElementById("built-in");
  const custom = document.getElementById("custom");
  const place = custom.querySelector(".place");
  for (const starter of data.starters) {
    if (starter.own) {
      place.before(card(starter));
    } else {
      builtIn.append(card(starter));
    }
  }

  // The app shows the menu a little below the button. The request gives the place of the
  // menu: its distances from the page's left and lower edges, each divided by the page's
  // width, so that they hold at every zoom.
  const openRecent = document.getElementById("open-recent");
  openRecent.addEventListener("click", () => {
    const button = openRecent.getBoundingClientRect();
    const place = {
      left: button.left / window.innerWidth,
      bottom: (window.innerHeight - button.bottom - 6) / window.innerWidth,
    };
    window.location.assign("open-recent?" + new URLSearchParams(place));
  });
})();
