// SPDX-License-Identifier: GPL-3.0-or-later

// The renderer's ambient types import the preload bridge from here. The Tauri
// port exposes the same object from `../renderer/src/api`, so this module only
// re-exports it for the type declarations to resolve.

export { api } from "../renderer/src/api";
