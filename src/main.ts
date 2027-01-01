import { invoke } from "@tauri-apps/api/core";
import { createApi } from "./api.ts";
import { mountSettings } from "./page.ts";
import "./styles.css";

void mountSettings(window, createApi(invoke));
