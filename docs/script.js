/* ==========================================================================
   SpecTrail Project Guide — Interactive Enhancements
   Zero-dependency vanilla JS for GitHub Pages static deployment
   ========================================================================== */

(function () {
  "use strict";

  const supportsPopover = Object.hasOwn(HTMLElement.prototype, "popover");

  /* ------------------------------------------------------------------------
     1. Responsive Navbar (single semantic <nav> + popover in narrow mode)
     ------------------------------------------------------------------------ */
  function initNavbar() {
    const header = document.querySelector(".site-header");
    const inner = header?.querySelector(".header-inner");
    const menu = document.getElementById("site-menu");
    const menuButton = header?.querySelector(".menu-button");
    if (!header || !inner || !menu || !menuButton) return;

    let lastHeaderWidth = 0;

    function isMenuOpen() {
      if (supportsPopover) {
        return menu.matches(":popover-open");
      }
      return menu.classList.contains("is-open");
    }

    function closeMenu() {
      if (supportsPopover) {
        if (menu.matches(":popover-open")) {
          menu.hidePopover();
        }
      } else {
        menu.classList.remove("is-open");
        menuButton.setAttribute("aria-expanded", "false");
      }
    }

    function updateNavLayout(forceMeasure) {
      const currentWidth = header.clientWidth;
      const isCurrentlyWide = header.classList.contains("is-wide");

      // While collapsed, only re-measure when width grows (or on initial run)
      if (!forceMeasure && !isCurrentlyWide && currentWidth <= lastHeaderWidth) {
        lastHeaderWidth = currentWidth;
        return;
      }
      lastHeaderWidth = currentWidth;

      const wasOpen = !isCurrentlyWide && isMenuOpen();

      header.classList.add("is-measuring");
      header.classList.add("is-wide");
      menu.removeAttribute("popover");

      const fitsInline = inner.scrollWidth <= inner.clientWidth + 1;

      if (fitsInline) {
        header.classList.add("is-wide");
        menu.classList.remove("is-open");
        menuButton.setAttribute("aria-expanded", "false");
      } else {
        header.classList.remove("is-wide");
        menu.setAttribute("popover", "auto");
        if (wasOpen) {
          if (supportsPopover) {
            try {
              menu.showPopover();
            } catch (_) {
              // Ignore if element cannot show popover yet
            }
          } else {
            menu.classList.add("is-open");
            menuButton.setAttribute("aria-expanded", "true");
          }
        }
      }

      requestAnimationFrame(() => {
        header.classList.remove("is-measuring");
      });
    }

    // Fallback toggle for browsers without native Popover API
    if (!supportsPopover) {
      menuButton.setAttribute("aria-expanded", "false");
      menuButton.addEventListener("click", () => {
        const nextOpen = !menu.classList.contains("is-open");
        menu.classList.toggle("is-open", nextOpen);
        menuButton.setAttribute("aria-expanded", String(nextOpen));
      });
      document.addEventListener("keydown", (event) => {
        if (event.key === "Escape" && menu.classList.contains("is-open")) {
          closeMenu();
          menuButton.focus();
        }
      });
    } else {
      menu.addEventListener("toggle", (event) => {
        menuButton.setAttribute("aria-expanded", String(event.newState === "open"));
      });
    }

    // Close collapsed popover menu when clicking an in-page link
    menu.addEventListener("click", (event) => {
      const link = event.target.closest("a");
      if (link && !header.classList.contains("is-wide")) {
        closeMenu();
      }
    });

    updateNavLayout(true);

    if ("ResizeObserver" in window) {
      const observer = new ResizeObserver(() => updateNavLayout(false));
      observer.observe(header);
      observer.observe(menu);
    } else {
      window.addEventListener("resize", () => updateNavLayout(true));
    }

    if (document.fonts && document.fonts.ready) {
      document.fonts.ready.then(() => updateNavLayout(true));
    }
  }

  /* ------------------------------------------------------------------------
     2. Accessible Tabs (roving tabindex + hidden="until-found" + beforematch)
     ------------------------------------------------------------------------ */
  function initTabs() {
    const tabWidgets = document.querySelectorAll("[data-tabs]");

    tabWidgets.forEach((widget) => {
      const tablist = widget.querySelector('[role="tablist"]');
      if (!tablist) return;

      const tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
      const panels = Array.from(widget.querySelectorAll('[role="tabpanel"]'));

      function selectTab(nextTab, moveFocus) {
        const idx = tabs.indexOf(nextTab);
        if (idx === -1) return;

        tabs.forEach((tab, i) => {
          const selected = i === idx;
          tab.setAttribute("aria-selected", String(selected));
          tab.tabIndex = selected ? 0 : -1;
        });

        panels.forEach((panel, i) => {
          const active = i === idx;
          if (active) {
            panel.removeAttribute("hidden");
            panel.tabIndex = 0;
          } else {
            panel.setAttribute("hidden", "until-found");
            panel.removeAttribute("tabindex");
          }
        });

        nextTab.scrollIntoView({ block: "nearest", inline: "nearest" });
        if (moveFocus) {
          nextTab.focus();
        }
      }

      tabs.forEach((tab) => {
        tab.addEventListener("click", () => selectTab(tab, false));

        tab.addEventListener("keydown", (event) => {
          const currentIdx = tabs.indexOf(tab);
          let targetIdx = null;

          if (event.key === "ArrowRight") {
            targetIdx = (currentIdx + 1) % tabs.length;
          } else if (event.key === "ArrowLeft") {
            targetIdx = (currentIdx - 1 + tabs.length) % tabs.length;
          } else if (event.key === "Home") {
            targetIdx = 0;
          } else if (event.key === "End") {
            targetIdx = tabs.length - 1;
          }

          if (targetIdx !== null) {
            event.preventDefault();
            selectTab(tabs[targetIdx], true);
          }
        });
      });

      // Keep tab state in sync when browser Find-in-Page reveals a hidden="until-found" panel
      panels.forEach((panel, i) => {
        panel.addEventListener("beforematch", () => {
          if (tabs[i]) {
            selectTab(tabs[i], false);
          }
        });
      });
    });
  }

  /* ------------------------------------------------------------------------
     3. Copy Command Buttons with Polite Live Region Announcement
     ------------------------------------------------------------------------ */
  function initCopyButtons() {
    const announcer = document.getElementById("copy-announcer");
    const buttons = document.querySelectorAll("[data-copy-target]");
    const isEnglish = (document.documentElement.lang || "").toLowerCase().startsWith("en");
    const copiedLabel = isEnglish ? "Copied!" : "コピーしました";
    const copiedAnnouncement = isEnglish
      ? "Command copied to clipboard."
      : "コマンドをクリップボードにコピーしました。";
    const failedAnnouncement = isEnglish
      ? "Failed to copy. Please select the text and copy it manually."
      : "コピーに失敗しました。テキストを選択してコピーしてください。";

    buttons.forEach((btn) => {
      btn.addEventListener("click", async () => {
        const targetId = btn.getAttribute("data-copy-target");
        const target = targetId ? document.getElementById(targetId) : null;
        if (!target) return;

        const text = (target.getAttribute("data-copy-text") || target.textContent || "").trim();
        if (!text) return;

        try {
          await navigator.clipboard.writeText(text);
          const originalLabel = btn.textContent;
          btn.textContent = copiedLabel;
          btn.classList.add("is-copied");
          if (announcer) {
            announcer.textContent = copiedAnnouncement;
          }
          window.setTimeout(() => {
            btn.textContent = originalLabel;
            btn.classList.remove("is-copied");
          }, 1800);
        } catch (_) {
          if (announcer) {
            announcer.textContent = failedAnnouncement;
          }
        }
      });
    });
  }

  /* ------------------------------------------------------------------------
     4. Scrollspy for In-Page Navigation Links
     ------------------------------------------------------------------------ */
  function initScrollspy() {
    const navLinks = Array.from(document.querySelectorAll('#site-menu a[href^="#"]'));
    if (!navLinks.length || !("IntersectionObserver" in window)) return;

    const sectionMap = new Map();
    navLinks.forEach((link) => {
      const id = link.getAttribute("href")?.slice(1);
      const section = id ? document.getElementById(id) : null;
      if (section) sectionMap.set(section, link);
    });

    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          const activeLink = sectionMap.get(entry.target);
          if (!activeLink) return;

          navLinks.forEach((link) => link.removeAttribute("aria-current"));
          activeLink.setAttribute("aria-current", "location");
        });
      },
      {
        rootMargin: "-25% 0px -60% 0px",
        threshold: 0,
      }
    );

    sectionMap.forEach((_, section) => observer.observe(section));
  }

  /* ------------------------------------------------------------------------
     5. Interactive 4-Layer Diagram Highlight
     ------------------------------------------------------------------------ */
  function initLayerHighlight() {
    const cards = Array.from(document.querySelectorAll(".layer-card[data-layer]"));
    const diagramRows = Array.from(document.querySelectorAll("[data-diagram-layer]"));
    if (!cards.length || !diagramRows.length) return;

    function highlightLayer(layerName) {
      cards.forEach((card) => {
        card.classList.toggle("is-highlighted", card.dataset.layer === layerName);
      });
    }

    function clearHighlight() {
      cards.forEach((card) => card.classList.remove("is-highlighted"));
    }

    diagramRows.forEach((row) => {
      const layer = row.getAttribute("data-diagram-layer");
      row.style.cursor = "pointer";
      row.addEventListener("mouseenter", () => highlightLayer(layer));
      row.addEventListener("mouseleave", clearHighlight);
      row.addEventListener("click", () => {
        highlightLayer(layer);
        const card = cards.find((c) => c.dataset.layer === layer);
        card?.scrollIntoView({ behavior: "smooth", block: "nearest" });
      });
    });
  }

  document.addEventListener("DOMContentLoaded", () => {
    initNavbar();
    initTabs();
    initCopyButtons();
    initScrollspy();
    initLayerHighlight();
  });
})();
