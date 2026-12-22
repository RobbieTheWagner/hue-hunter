'use strict';

// The plugin serves this page and calls window.__hueHunter.frame with every
// sampled frame. The page reports input by requesting paths the plugin reads.

const DIAMETER_ZOOM_THROTTLE_MS = 300;

const magnifier = document.getElementById('magnifier');
const circle = document.getElementById('circle');
const grid = document.getElementById('grid');
const colorName = document.getElementById('color-name');
const hexCode = document.getElementById('hex-code');

let diameter = 0;
let gridSize = 0;
let pixels = [];
let shownHex = [];
let lastDiameterZoom = 0;

function send(input) {
  void fetch(`input/${input}`, { method: 'POST' });
}

/** Sizes the circle and its grid, rebuilding the squares when their count changes. */
function layout(nextDiameter, nextGridSize) {
  if (nextDiameter === diameter && nextGridSize === gridSize) {
    return;
  }
  if (nextDiameter !== diameter) {
    circle.style.width = `${nextDiameter}px`;
    circle.style.height = `${nextDiameter}px`;
  }

  const square = nextDiameter / nextGridSize;
  grid.style.width = `${nextDiameter}px`;
  grid.style.height = `${nextDiameter}px`;
  grid.style.gridTemplateColumns = `repeat(${nextGridSize}, ${square}px)`;
  grid.style.gridTemplateRows = `repeat(${nextGridSize}, ${square}px)`;

  if (nextGridSize !== gridSize) {
    const count = nextGridSize * nextGridSize;
    pixels = Array.from({ length: count }, (_, index) => {
      const pixel = document.createElement('div');
      pixel.className = index === Math.floor(count / 2) ? 'pixel center' : 'pixel';
      return pixel;
    });
    grid.replaceChildren(...pixels);
    shownHex = [];
  }

  diameter = nextDiameter;
  gridSize = nextGridSize;
}

/**
 * `position` is the cursor in CSS pixels. `frame.pixels` is `gridSize` rows
 * of `gridSize` colors centered on it.
 */
function frame(position, frame) {
  magnifier.style.transform = `translate(${position.x - 100}px, ${position.y - 100}px)`;
  circle.classList.remove('hidden');

  colorName.textContent = frame.colorName ? `${frame.colorName}:` : '';
  colorName.hidden = !frame.colorName;
  hexCode.textContent = frame.centerColor.hex;

  layout(frame.diameter, frame.gridSize);
  frame.pixels.flat().forEach((color, index) => {
    if (pixels[index] && shownHex[index] !== color.hex) {
      shownHex[index] = color.hex;
      pixels[index].style.backgroundColor = color.hex;
    }
  });
}

window.__hueHunter = { frame };

document.addEventListener('click', () => send('select'));

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') {
    send('cancel');
  }
});

document.addEventListener(
  'wheel',
  (event) => {
    event.preventDefault();
    const delta = event.deltaY > 0 ? -1 : 1;

    if (event.altKey) {
      send(`zoom-density/${delta}`);
      return;
    }
    const now = Date.now();
    if (now - lastDiameterZoom < DIAMETER_ZOOM_THROTTLE_MS) {
      return;
    }
    lastDiameterZoom = now;
    send(`zoom-diameter/${delta}`);
  },
  { passive: false }
);

layout(180, 9);
window.focus();
