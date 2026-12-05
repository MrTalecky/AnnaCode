const portraitKey = 'annacode/workspace-portrait/v1';

const palettes = [
  ['#282340', '#B6A8F0', '#F1D2E3'],
  ['#203936', '#8FCAA9', '#F4D6A1'],
  ['#3E2729', '#EEA28B', '#F7DBB6'],
  ['#203551', '#93B9ED', '#D6EBE1'],
  ['#3B301F', '#E6BE80', '#F5DEF0'],
  ['#342948', '#CCA1DB', '#DFE4A1'],
] as const;

let portrait: string | undefined;

export function localWorkspacePortrait(): string | undefined {
  if (portrait) return portrait;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 96;
  const brush = canvas.getContext('2d');
  if (!brush) return;

  // Persist the seed, so a display-name change never changes the profile's image.
  let seed = crypto.getRandomValues(new Uint32Array(1))[0];
  try {
    const saved = localStorage.getItem(portraitKey);
    if (saved && /^[0-9a-f]{8}$/.test(saved)) seed = Number.parseInt(saved, 16);
    else localStorage.setItem(portraitKey, seed.toString(16).padStart(8, '0'));
  } catch {
    // When storage is unavailable, the in-memory portrait still lasts for this run.
  }

  const [ink, enamel, accent] = palettes[(seed >>> 24) % palettes.length];
  const glaze = brush.createLinearGradient(0, 0, 96, 96);
  glaze.addColorStop(0, ink);
  glaze.addColorStop(1, '#161927');
  brush.fillStyle = glaze;
  brush.fillRect(0, 0, 96, 96);

  brush.translate(48, 48);
  brush.rotate((((seed >>> 12) & 7) - 3.5) * Math.PI / 20);
  brush.fillStyle = enamel;
  brush.lineCap = 'round';
  brush.lineWidth = 6;
  brush.strokeStyle = enamel;
  const radius = 23 + ((seed >>> 4) & 3);
  const circle = (x: number, y: number, r: number) => {
    brush.beginPath();
    brush.arc(x, y, r, 0, Math.PI * 2);
    brush.fill();
  };

  switch (seed & 3) {
    case 0:
      // An offset moon with a small point of light.
      circle(-5, 2, radius);
      brush.fillStyle = ink;
      circle(5, -6, radius - 4);
      break;
    case 1:
      // Paired petals share an axis and overlap at the center.
      brush.beginPath();
      brush.ellipse(-10, 4, 18, radius, Math.PI / 5, 0, Math.PI * 2);
      brush.ellipse(10, -5, 18, radius, Math.PI / 5, 0, Math.PI * 2);
      brush.fill();
      brush.strokeStyle = ink;
      brush.beginPath();
      brush.moveTo(11, -16);
      brush.quadraticCurveTo(13, 3, -9, 17);
      brush.stroke();
      break;
    case 2:
      for (let index = 0; index < 3; index++) {
        const length = 28 + index * 6;
        const x = -length / 2 - 4 + index * 4;
        const y = index * 13 - 15;
        brush.lineWidth = 8;
        brush.beginPath();
        brush.moveTo(x + 4, y);
        brush.lineTo(x + length - 4, y);
        brush.stroke();
      }
      break;
    case 3:
      brush.beginPath();
      brush.arc(0, 1, radius - 2, -.42, Math.PI * 1.53);
      brush.stroke();
      circle(-1, 2, 9);
      break;
  }

  brush.fillStyle = accent;
  circle(17 + ((seed >>> 8) & 3), -21 + ((seed >>> 10) & 3), 5);
  portrait = canvas.toDataURL('image/png');
  return portrait;
}
