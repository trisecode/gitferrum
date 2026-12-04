import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

async function start() {
  // End-to-end test mode only; dropped from normal builds.
  if (import.meta.env.VITE_E2E === "1") {
    const { installE2EBridge } = await import("./e2e/bridge");
    installE2EBridge();
  }
  return mount(App, { target: document.getElementById("app")! });
}

export default start();
