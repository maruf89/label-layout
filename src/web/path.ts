// Web version: replaces `@tauri-apps/api/path`.
import { invoke } from './core'

export const downloadDir = async () => (await invoke<{ exports: string }>('server_info')).exports
