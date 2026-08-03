(() => {
  const root = document.querySelector('[data-zone="iphone"]');
  if (!root) return;
const order = ["colors", "display", "ceramic", "camera", "action", "island"];
  const colorNames = {
    lavender: "Lavender",
    sage: "Sage",
    mist: "Mist Blue",
    white: "White",
    black: "Black",
  };
  // Official Apple product-viewer assets from apple.com/iphone-17
  const colorImages = {
    lavender: "assets/apple-colors-lavender.jpg",
    sage: "assets/apple-colors-sage.jpg",
    mist: "assets/apple-colors-mist.jpg",
    white: "assets/apple-colors-white.jpg",
    black: "assets/apple-colors-black.jpg",
  };
  const images = {
    display: {
      start: "assets/apple-display-start.jpg",
      end: "assets/apple-display.jpg",
    },
    ceramic: "assets/apple-ceramic.jpg",
    camera: "assets/apple-camera.jpg",
    action: {
      start: "assets/apple-action-start.jpg",
      end: "assets/apple-action.jpg",
    },
    island: "assets/apple-island.jpg",
  };
  const defaultSrc = "assets/apple-initial.jpg";

  const card = root.querySelector("[data-card]");
  const featuresEl = root.querySelector("[data-features]");
  const stageA = root.querySelector("[data-stage-a]");
  const stageB = root.querySelector("[data-stage-b]");
  const colorNameEl = root.querySelector("[data-color-name]");
  const activeSwatch = root.querySelector("[data-active-swatch]");
  if (!card || !stageA || !stageB || !featuresEl) return;

  let current = null;
  let color = "lavender";
  let activeLayer = stageA;
  let hiddenLayer = stageB;
  let fadeToken = 0;
  let sequenceTimer = 0;

  requestAnimationFrame(() => featuresEl.classList.add("is-ready"));
  if (activeSwatch) activeSwatch.style.background = "#d7c6e0";

  function setStage(src, { duration = 900 } = {}) {
    if (!src || activeLayer.getAttribute("src") === src) return Promise.resolve();
    const token = ++fadeToken;
    const next = hiddenLayer;
    const prev = activeLayer;

    return new Promise((resolve) => {
      const startFade = () => {
        if (token !== fadeToken) return resolve();
        next.style.transition = `opacity ${duration}ms ease-in-out`;
        prev.style.transition = `opacity ${duration}ms ease-in-out`;
        next.style.zIndex = "2";
        prev.style.zIndex = "1";
        void next.offsetWidth;
        next.classList.add("is-active");
        prev.classList.remove("is-active");
        window.setTimeout(() => {
          if (token !== fadeToken) return resolve();
          activeLayer = next;
          hiddenLayer = prev;
          next.style.zIndex = "";
          prev.style.zIndex = "";
          resolve();
        }, duration + 40);
      };

      const run = () => {
        if (token !== fadeToken) return resolve();
        requestAnimationFrame(() => requestAnimationFrame(startFade));
      };

      if (next.getAttribute("src") === src && next.complete) {
        run();
        return;
      }

      next.onload = () => {
        next.onload = null;
        run();
      };
      next.src = src;
      if (next.complete) {
        next.onload = null;
        run();
      }
    });
  }

  async function playSequence(entry) {
    window.clearTimeout(sequenceTimer);
    if (typeof entry === "string") {
      await setStage(entry);
      return;
    }
    if (entry.start) {
      await setStage(entry.start, { duration: 700 });
      sequenceTimer = window.setTimeout(() => {
        setStage(entry.end, { duration: 1100 });
      }, 180);
    } else {
      await setStage(entry.end || entry);
    }
  }

  function openFeature(id, direction) {
    current = id;
    card.classList.add("is-open");

    order.forEach((fid) => {
      const pill = root.querySelector(`[data-feature="${fid}"]`);
      const panel = root.querySelector(`[data-panel="${fid}"]`);
      const on = fid === id;
      pill?.classList.toggle("is-open", on);
      panel?.classList.toggle("is-visible", on);
    });

    if (direction) {
      featuresEl.classList.remove("is-shift-up", "is-shift-down");
      void featuresEl.offsetWidth;
      featuresEl.classList.add(direction === "up" ? "is-shift-up" : "is-shift-down");
      window.setTimeout(() => {
        featuresEl.classList.remove("is-shift-up", "is-shift-down");
      }, 340);
    }

    if (id === "colors") {
      playSequence(colorImages[color]);
      if (colorNameEl) colorNameEl.textContent = colorNames[color];
    } else {
      playSequence(images[id]);
    }
  }

  function closeAll() {
    current = null;
    window.clearTimeout(sequenceTimer);
    card.classList.remove("is-open");
    order.forEach((fid) => {
      root.querySelector(`[data-feature="${fid}"]`)?.classList.remove("is-open");
      root.querySelector(`[data-panel="${fid}"]`)?.classList.remove("is-visible");
    });
    setStage(defaultSrc);
  }

  root.querySelectorAll("[data-feature]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.feature;
      if (current === id) {
        closeAll();
        return;
      }
      openFeature(id);
    });
  });

  root.querySelector("[data-prev]")?.addEventListener("click", () => {
    const i = current ? order.indexOf(current) : 0;
    openFeature(order[(i - 1 + order.length) % order.length], "up");
  });

  root.querySelector("[data-next]")?.addEventListener("click", () => {
    const i = current ? order.indexOf(current) : -1;
    openFeature(order[(i + 1) % order.length], "down");
  });

  root.querySelector("[data-close]")?.addEventListener("click", closeAll);

  root.querySelectorAll("[data-color]").forEach((btn) => {
    btn.addEventListener("click", () => {
      color = btn.dataset.color;
      root.querySelectorAll("[data-color]").forEach((b) => b.classList.remove("is-selected"));
      btn.classList.add("is-selected");
      const c = getComputedStyle(btn).getPropertyValue("--c").trim();
      if (activeSwatch) activeSwatch.style.background = c;
      if (colorNameEl) colorNameEl.textContent = colorNames[color];
      openFeature("colors");
    });
  });

  /* mouse-follow parallax */
  if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    const state = {
      nx: 0,
      ny: 0,
      cx: 0,
      cy: 0,
      hovering: false,
      phase: Math.random() * Math.PI * 2,
    };

    card.addEventListener("pointermove", (e) => {
      const r = card.getBoundingClientRect();
      state.nx = ((e.clientX - r.left) / r.width - 0.5) * 2;
      state.ny = ((e.clientY - r.top) / r.height - 0.5) * 2;
      state.hovering = true;
    });
    card.addEventListener("pointerleave", () => {
      state.hovering = false;
    });

    const tick = (t) => {
      const idleX = Math.sin(t * 0.00065 + state.phase) * 0.42;
      const idleY = Math.cos(t * 0.0005 + state.phase * 1.2) * 0.42;
      const tx = state.hovering ? state.nx : idleX;
      const ty = state.hovering ? state.ny : idleY;
      state.cx += (tx - state.cx) * 0.06;
      state.cy += (ty - state.cy) * 0.06;
      const amp = state.hovering ? 26 : 9;
      const rot = state.cx * 1.05;
      const sc = 1 + Math.abs(state.cx) * 0.01 + Math.abs(state.cy) * 0.007;
      [stageA, stageB].forEach((node) => {
        node.style.setProperty("--tx", `${(state.cx * amp).toFixed(2)}px`);
        node.style.setProperty("--ty", `${(state.cy * amp).toFixed(2)}px`);
        node.style.setProperty("--rot", `${rot.toFixed(3)}deg`);
        node.style.setProperty("--sc", sc.toFixed(4));
      });
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  const preload = [
    defaultSrc,
    ...Object.values(colorImages),
    images.ceramic,
    images.camera,
    images.island,
    images.display.start,
    images.display.end,
    images.action.start,
    images.action.end,
  ];
  preload.forEach((src) => {
    const img = new Image();
    img.src = src;
  });
})();
