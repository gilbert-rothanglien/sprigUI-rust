const el = id => document.getElementById(id);
const canvas = document.querySelector("canvas");
const ctx = canvas.getContext("2d");
const controls = ["petals", "twist", "width"].map(el);
const palettes = [
  ["Fern", "#063e38", "#139672", "#d9ef66"],
  ["Tide", "#19245d", "#197bd2", "#74f6f3"],
  ["Iris", "#39145d", "#9756cb", "#ffbde9"],
  ["Coral", "#771640", "#e34854", "#ffc478"],
  ["Amber", "#7c300a", "#ed8822", "#fff392"]
];
const swatches = palettes.map(([name, dark, mid, light], i) => {
  const radio = document.createElement("input");
  radio.type = "radio";
  radio.name = "palette";
  radio.title = name;
  radio.setAttribute("aria-label", name);
  radio.checked = i === 0;
  radio.style.background = "linear-gradient(135deg," + light + "," + mid + " 55%," + dark + ")";
  el("colors").append(radio);
  return radio;
});

const tau = 2 * Math.PI;
function draw() {
  pending = false;
  const scale = Math.min(devicePixelRatio, 2);
  const w = Math.round(canvas.clientWidth * scale);
  const h = Math.round(canvas.clientHeight * scale);
  const [n, twist, width] = controls.map(input => input.valueAsNumber);
  const [name, dark, mid, light] = palettes[swatches.findIndex(s => s.checked)];
  const key = [w,h,n,twist,width,name].join();
  if (lastFrame === key || !w || !h) return;
  lastFrame = key;
  controls.forEach((input, i) => {
    const label = input.value + ["", "°", "%"][i];
    if (input.previousElementSibling.value !== label) input.previousElementSibling.value = label;
  });
  canvas.setAttribute("aria-label", name + " flower with " + n + " petals");
  if (w !== canvas.width || h !== canvas.height) {
    canvas.width = w;
    canvas.height = h;
  }
  ctx.resetTransform();
  ctx.clearRect(0, 0, w, h);
  ctx.translate(w / 2, h / 2);
  const unit = Math.min(w, h) / (510 * .86);
  ctx.scale(unit, unit);
  const fill = ctx.createLinearGradient(0, 0, 0, -214);
  fill.addColorStop(0, dark);
  fill.addColorStop(.52, mid + "c0");
  fill.addColorStop(1, light + "b8");
  ctx.fillStyle = fill;
  ctx.strokeStyle = dark + "65";
  const bend = twist * 1.15;
  const span = width * 1.12;
  const petal = new Path2D();
  petal.moveTo(0, 0);
  petal.bezierCurveTo(bend - span, -64, -span, -188, 0, -214);
  petal.bezierCurveTo(span, -188, bend + span, -64, 0, 0);
  for (let layer = 0; layer < 3; layer++) {
    ctx.save();
    const size = 0.71 ** layer;
    ctx.scale(size, size);
    ctx.rotate(layer * Math.PI / n);
    for (let i = 0; i < n; i++) {
      ctx.rotate(tau / n);
      ctx.fill(petal);
      ctx.stroke(petal);
    }
    ctx.restore();
  }
  ctx.fillStyle = dark;
  ctx.beginPath();
  ctx.arc(0, 0, 29, 0, tau);
  ctx.fill();
  ctx.fillStyle = light;
  ctx.fill(seeds);
}

const seeds = new Path2D();
for (let i = 1; i <= 96; i++) {
  const r = 2.6 * Math.sqrt(i);
  const x = r * Math.cos(i * 2.4), y = r * Math.sin(i * 2.4);
  seeds.moveTo(x + 1.45, y);
  seeds.arc(x, y, 1.45, 0, tau);
}
let lastFrame;
let pending = false;
function schedule() {
  if (!pending) requestAnimationFrame(draw);
  pending = true;
}
new ResizeObserver(schedule).observe(canvas);
document.addEventListener("input", schedule);
let figure = 1;
function apply(values, palette) {
  controls.forEach((input, i) => input.value = values[i]);
  swatches[palette].checked = true;
  el("figure").textContent = String(figure).padStart(2, "0");
  schedule();
}
el("reset").onclick = () => {
  figure = 1;
  apply(controls.map(input => input.defaultValue), 0);
};
el("shuffle").onclick = () => window.ipc.postMessage("shuffle");
window.addEventListener("sprig", ({detail: {name, data}}) => {
  if (name === "ready") {
    el("version").textContent = "Sprig UI v" + data.version;
    el("status").textContent = "Connected";
    el("status").classList.add("live");
    el("shuffle").disabled = false;
  } else if (name === "shuffle") {
    figure++;
    apply([5 + data % 28, ((data >>> 8) % 161) - 80, 10 + ((data >>> 16) % 81)],
      (data >>> 24) % palettes.length);
  }
});
draw();
window.ipc.postMessage("ready");
