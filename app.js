(() => {
  /* —— Sticky nav theme —— */
  const nav = document.querySelector("[data-nav]");
  const iphoneZone = document.querySelector("[data-iphone-zone]");
  if (nav && iphoneZone) {
    const io = new IntersectionObserver(
      ([entry]) => nav.classList.toggle("is-light", entry.isIntersecting && entry.intersectionRatio > 0.12),
      { threshold: [0.12, 0.25, 0.5] }
    );
    io.observe(iphoneZone);
  }

  /* —— Scroll reveals —— */
  const reveals = document.querySelectorAll(".reveal");
  if (reveals.length) {
    const rio = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-in");
            rio.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.16, rootMargin: "0px 0px -6% 0px" }
    );
    reveals.forEach((el) => rio.observe(el));
  }

  /* —— iPad carousel —— */
  const track = document.querySelector("[data-track]");
  const slides = [...document.querySelectorAll(".slide")];
  const dotsWrap = document.querySelector("[data-dots]");
  const playBtn = document.querySelector("[data-play]");

  if (track && slides.length && dotsWrap && playBtn) {
    const DURATION = 4200;
    document.documentElement.style.setProperty("--carousel-ms", `${DURATION}ms`);

    let index = 1;
    let playing = true;
    let timer;
    let startedAt = 0;
    let remaining = DURATION;
    let syncingScroll = false;

    playBtn.innerHTML = `
      <span class="play-icon" aria-hidden="true">
        <span class="bar bar-left"></span>
        <span class="bar bar-right"></span>
      </span>
    `;

    slides.forEach((_, i) => {
      const b = document.createElement("button");
      b.className = "dot";
      b.type = "button";
      b.setAttribute("aria-label", `Slide ${i + 1}`);
      b.innerHTML = '<span class="dot-progress"></span>';
      b.addEventListener("click", () => go(i));
      dotsWrap.appendChild(b);
    });

    const dots = [...dotsWrap.querySelectorAll(".dot")];

    function clearTimer() {
      clearTimeout(timer);
      timer = null;
    }

    function armTimer(ms) {
      clearTimer();
      remaining = ms;
      startedAt = performance.now();
      if (!playing) return;
      timer = setTimeout(() => go(index + 1), ms);
    }

    function setActiveDot(activeIndex, { resetFill = true } = {}) {
      dots.forEach((d, n) => {
        const isActive = n === activeIndex;
        d.classList.toggle("is-active", isActive);
        d.classList.toggle("is-paused", isActive && !playing);
        const fill = d.querySelector(".dot-progress");
        if (!fill) return;
        if (!isActive) {
          fill.classList.remove("is-animating");
          fill.style.width = "";
          return;
        }
        if (resetFill) {
          fill.classList.remove("is-animating");
          void fill.offsetWidth;
          fill.classList.add("is-animating");
        } else if (!fill.classList.contains("is-animating")) {
          fill.classList.add("is-animating");
        }
      });
    }

    function go(i) {
      index = (i + slides.length) % slides.length;
      syncingScroll = true;

      const slide = slides[index];
      const left = slide.offsetLeft - (track.clientWidth - slide.offsetWidth) / 2;
      track.scrollTo({ left: Math.max(0, left), behavior: "smooth" });

      slides.forEach((s, n) => s.classList.toggle("is-active", n === index));
      setActiveDot(index, { resetFill: true });
      armTimer(DURATION);
      setTimeout(() => { syncingScroll = false; }, 500);
    }

    playBtn.addEventListener("click", () => {
      playing = !playing;
      playBtn.classList.toggle("is-paused", !playing);
      playBtn.setAttribute("aria-label", playing ? "Pause carousel" : "Play carousel");
      const active = dots[index];
      if (!active) return;
      if (playing) {
        active.classList.remove("is-paused");
        armTimer(remaining > 200 ? remaining : DURATION);
      } else {
        remaining = Math.max(200, remaining - (performance.now() - startedAt));
        active.classList.add("is-paused");
        clearTimer();
      }
    });

    let scrollWait;
    track.addEventListener("scroll", () => {
      if (syncingScroll) return;
      clearTimeout(scrollWait);
      scrollWait = setTimeout(() => {
        const center = track.scrollLeft + track.clientWidth / 2;
        let best = 0;
        let bestDist = Infinity;
        slides.forEach((s, i) => {
          const mid = s.offsetLeft + s.offsetWidth / 2;
          const d = Math.abs(mid - center);
          if (d < bestDist) { bestDist = d; best = i; }
        });
        if (best !== index) go(best);
      }, 90);
    });

    requestAnimationFrame(() => go(index));
  }

  /* —— iPhone explorer (inline) —— */
  const stageA = document.querySelector("[data-stage-a]");
  const stageB = document.querySelector("[data-stage-b]");
  const colorNote = document.querySelector("[data-color-note]");
  const activeSwatch = document.querySelector("[data-active-swatch]");
  const featuresEl = document.querySelector("[data-features]");
  if (!stageA || !stageB || !featuresEl) return;

  const featureOrder = ["colors", "display", "ceramic", "camera", "action", "island"];
  const images = {
    colors: {
      lavender: "assets/iphone-angle-lavender.jpg?v=8",
      sage: "assets/iphone-color-sage.jpg?v=8",
      mist: "assets/iphone-color-mist.jpg?v=8",
      white: "assets/iphone-color-white.jpg?v=8",
    },
    display: "assets/iphone-front-display.jpg?v=12",
    ceramic: "assets/iphone-ceramic.jpg?v=12",
    camera: "assets/iphone-camera-hand.jpg?v=10",
    action: "assets/iphone-action.jpg?v=8",
    island: "assets/iphone-island.jpg?v=8",
  };
  const colorNames = {
    lavender: "Lavender",
    sage: "Sage",
    mist: "Mist Blue",
    white: "White",
  };

  let current = null;
  let color = "lavender";
  let activeLayer = stageA;
  let hiddenLayer = stageB;
  let fadeToken = 0;

  const spinCard = document.querySelector("[data-explorer]");
  if (spinCard) {
    const io = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) {
          featuresEl.classList.add("is-ready");
          io.disconnect();
        }
      },
      { threshold: 0.25 }
    );
    io.observe(spinCard);
  } else {
    featuresEl.classList.add("is-ready");
  }

  function setStage(src) {
    if (!src || activeLayer.getAttribute("src") === src) return;
    const token = ++fadeToken;
    const next = hiddenLayer;
    const prev = activeLayer;

    const startFade = () => {
      if (token !== fadeToken) return;
      // put incoming under outgoing, then crossfade
      next.style.zIndex = "2";
      prev.style.zIndex = "1";
      void next.offsetWidth;
      next.classList.add("is-active");
      prev.classList.remove("is-active");

      window.setTimeout(() => {
        if (token !== fadeToken) return;
        activeLayer = next;
        hiddenLayer = prev;
        next.style.zIndex = "";
        prev.style.zIndex = "";
      }, 1150);
    };

    const run = () => {
      if (token !== fadeToken) return;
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
  }

  function openFeature(id, direction) {
    current = id;
    featureOrder.forEach((fid) => {
      const pill = document.querySelector(`[data-feature="${fid}"]`);
      const panel = document.querySelector(`[data-panel="${fid}"]`);
      const isActive = fid === id;
      pill.classList.toggle("is-open", isActive);
      panel.classList.toggle("is-visible", isActive);
    });

    if (direction) {
      featuresEl.classList.remove("is-shift-up", "is-shift-down");
      void featuresEl.offsetWidth;
      featuresEl.classList.add(direction === "up" ? "is-shift-up" : "is-shift-down");
      setTimeout(() => featuresEl.classList.remove("is-shift-up", "is-shift-down"), 320);
    }

    if (id === "colors") {
      setStage(images.colors[color]);
      if (activeSwatch) {
        activeSwatch.style.background = getComputedStyle(
          document.querySelector(`[data-color="${color}"]`)
        ).getPropertyValue("--c");
      }
    } else {
      setStage(images[id]);
    }
  }

  document.querySelectorAll("[data-feature]").forEach((btn) => {
    btn.addEventListener("click", () => openFeature(btn.dataset.feature));
  });

  document.querySelector("[data-prev]").addEventListener("click", () => {
    const i = current ? featureOrder.indexOf(current) : 0;
    openFeature(featureOrder[(i - 1 + featureOrder.length) % featureOrder.length], "up");
  });

  document.querySelector("[data-next]").addEventListener("click", () => {
    const i = current ? featureOrder.indexOf(current) : -1;
    openFeature(featureOrder[(i + 1) % featureOrder.length], "down");
  });

  document.querySelectorAll("[data-color]").forEach((btn) => {
    btn.addEventListener("click", () => {
      color = btn.dataset.color;
      document.querySelectorAll("[data-color]").forEach((b) => b.classList.remove("is-selected"));
      btn.classList.add("is-selected");
      if (colorNote) colorNote.textContent = `iPhone 17 shown in ${colorNames[color]}.`;
      if (activeSwatch) activeSwatch.style.background = getComputedStyle(btn).getPropertyValue("--c");
      openFeature("colors");
    });
  });

  /* —— Mouse parallax / idle drift (motion demo style) —— */
  if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    const zones = [];

    function bindZone(container, getNodes, opts) {
      if (!container) return;
      const state = {
        nx: 0,
        ny: 0,
        cx: 0,
        cy: 0,
        hovering: false,
        strength: opts.strength,
        rotate: opts.rotate,
        scale: opts.scale,
        ease: opts.ease,
        idle: opts.idle,
        phase: Math.random() * Math.PI * 2,
      };
      const onMove = (e) => {
        const r = container.getBoundingClientRect();
        state.nx = ((e.clientX - r.left) / r.width - 0.5) * 2;
        state.ny = ((e.clientY - r.top) / r.height - 0.5) * 2;
        state.hovering = true;
      };
      const onLeave = () => {
        state.hovering = false;
      };
      container.addEventListener("pointermove", onMove);
      container.addEventListener("pointerleave", onLeave);
      zones.push({ state, getNodes });
    }

    const apply = (nodes, tx, ty, rot, sc) => {
      nodes.forEach((node) => {
        if (!node) return;
        node.style.setProperty("--tx", `${tx.toFixed(2)}px`);
        node.style.setProperty("--ty", `${ty.toFixed(2)}px`);
        node.style.setProperty("--rot", `${rot.toFixed(3)}deg`);
        node.style.setProperty("--sc", sc.toFixed(4));
      });
    };

    bindZone(
      document.querySelector("[data-explorer]") || document.querySelector(".spin-card"),
      () => [...document.querySelectorAll(".stage-img")],
      { strength: 36, rotate: 1.4, scale: 0.022, ease: 0.07, idle: 11 }
    );
    bindZone(
      document.querySelector(".hero-visual"),
      () => {
        const img = document.querySelector(".hero-visual img");
        return img ? [img] : [];
      },
      { strength: 22, rotate: 0.7, scale: 0.012, ease: 0.06, idle: 8 }
    );
    bindZone(
      document.querySelector(".media-card"),
      () => {
        const img = document.querySelector(".media-card img");
        return img ? [img] : [];
      },
      { strength: 26, rotate: 0.9, scale: 0.015, ease: 0.07, idle: 9 }
    );
    document.querySelectorAll(".slide").forEach((slide, i) => {
      bindZone(
        slide,
        () => {
          const img = slide.querySelector("img");
          return img ? [img] : [];
        },
        {
          strength: 20,
          rotate: 0.55,
          scale: 0.012,
          ease: 0.065,
          idle: 7 + i,
        }
      );
    });

    const tick = (t) => {
      zones.forEach(({ state, getNodes }) => {
        const idleX = Math.sin(t * 0.0007 + state.phase) * 0.55;
        const idleY = Math.cos(t * 0.00055 + state.phase * 1.3) * 0.55;
        const txTarget = state.hovering ? state.nx : idleX;
        const tyTarget = state.hovering ? state.ny : idleY;
        state.cx += (txTarget - state.cx) * state.ease;
        state.cy += (tyTarget - state.cy) * state.ease;
        const amp = state.hovering ? state.strength : state.idle;
        const rot = state.cx * state.rotate;
        const sc = 1 + Math.abs(state.cx) * state.scale * 0.5 + Math.abs(state.cy) * state.scale * 0.35;
        apply(getNodes(), state.cx * amp, state.cy * amp, rot, sc);
      });
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }
})();
