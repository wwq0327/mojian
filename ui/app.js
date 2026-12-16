// 墨见前端：只做三件事——取文档、显示、打印。
const { invoke } = window.__TAURI__.core;
const { getCurrentWindow } = window.__TAURI__.window;
const { listen } = window.__TAURI__.event;

const body = document.getElementById("body");
const nameEl = document.getElementById("name");
const hint = document.getElementById("hint");
const err = document.getElementById("err");
const printBtn = document.getElementById("print");

const APP_NAME = "墨见";

async function open(path) {
  try {
    const doc = await invoke("load_markdown", { path });
    body.innerHTML = doc.html;
    nameEl.textContent = doc.title;
    document.title = doc.title;
    err.hidden = true;
    hint.hidden = true;
    window.scrollTo(0, 0);
    // 原生窗口标题；失败不影响预览
    try {
      await getCurrentWindow().setTitle(doc.title);
    } catch (_) {}
  } catch (e) {
    body.innerHTML = "";
    nameEl.textContent = APP_NAME;
    document.title = APP_NAME;
    err.textContent = `打不开 ${path}：${e}`;
    err.hidden = false;
  }
}

async function printDoc() {
  try {
    await invoke("print_window");
  } catch (_) {
    // Tauri 打印通道不可用时，退回 WebKitGTK 自带的打印对话框
    window.print();
  }
}

printBtn.addEventListener("click", printDoc);
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "p") {
    e.preventDefault();
    printDoc();
  }
});

// 预览器里点链接不应把窗口导航走
document.addEventListener("click", (e) => {
  const link = e.target.closest("a");
  if (link) e.preventDefault();
});

listen("tauri://drag-drop", (event) => {
  const paths = event.payload && event.payload.paths;
  document.body.classList.remove("dragging");
  if (paths && paths.length > 0) open(paths[0]);
});
listen("tauri://drag-enter", () => document.body.classList.add("dragging"));
listen("tauri://drag-leave", () => document.body.classList.remove("dragging"));

(async () => {
  try {
    const initial = await invoke("initial_path");
    if (initial) {
      await open(initial);
    } else {
      hint.hidden = false;
    }
  } catch (e) {
    err.textContent = `启动失败：${e}`;
    err.hidden = false;
  }
})();
