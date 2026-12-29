// 选中模型/设备的本地存量迁移与配置回写。
import { configValue, updateConfig } from "#libs/hooks/config.svelte";
import { DEFAULT_DEVICE_ID, serviceState } from "#libs/hooks/service-state.svelte";

/** 选中模型持久化键：迁移期兼容存量，迁入后端配置后清理；改名即视为放弃老用户存量 */
export const SELECTED_MODEL_STORAGE_KEY = "app.service-selected-model";
/** 选中设备持久化键：迁移期兼容存量，迁入后端配置后清理；改名即视为放弃老用户存量 */
export const SELECTED_DEVICE_STORAGE_KEY = "app.service-selected-device";
/** 选中项的配置键：后端 `config.json` 是唯一状态源 */
type SelectionConfigKey = "service_selected_model" | "service_selected_device";

/** 读存量选中：缺失、空串、存储不可用一律回落 `null`，调用方走默认选中逻辑 */
export function loadStoredSelection(key: string): string | null {
  try {
    if (typeof localStorage === "undefined") return null;
    const stored = localStorage.getItem(key)?.trim();
    return stored ? stored : null;
  } catch {
    // 隐私模式等存储不可用时按无存量处理，不阻塞水合
    return null;
  }
}

/** 清理已迁移 / 已失效的存量键：落盘失败静默忽略，下次启动再清理 */
function removeStoredSelection(key: string): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.removeItem(key);
  } catch {
    // 存储不可用时忽略
  }
}

/** 取出可迁移的 localStorage 存量：配置已有值或存量失效时直接清理并返回 `null` */
function takeLegacySelection(
  storageKey: string,
  configKey: SelectionConfigKey,
  isValid: (id: string) => boolean,
): string | null {
  const legacy = loadStoredSelection(storageKey);
  if (legacy == null) return null;
  if (configValue(configKey, "").trim() === "" && isValid(legacy)) {
    return legacy;
  }
  removeStoredSelection(storageKey);
  return null;
}

/** 按配置与已加载清单解析选中模型：配置值有效优先，否则回落首个就绪模型 */
function resolveModelSelection(): string | null {
  const stored = configValue("service_selected_model", "").trim();
  if (stored !== "" && serviceState.models.some((entry) => entry.id === stored)) {
    return stored;
  }
  return serviceState.models[0]?.id ?? null;
}

/** 按配置与已加载清单解析选中设备：配置值有效优先，否则系统默认→物理默认→首个设备 */
function resolveDeviceSelection(): string | null {
  const stored = configValue("service_selected_device", "").trim();
  if (stored !== "" && serviceState.devices.some((device) => device.id === stored)) {
    return stored;
  }
  return (
    serviceState.devices.find((device) => device.id === DEFAULT_DEVICE_ID)?.id ??
    serviceState.devices.find((device) => device.is_default)?.id ??
    serviceState.devices[0]?.id ??
    null
  );
}

/** 把解析后的模型选中写回配置（旧存量优先迁移），失败保留存量键待下次重试 */
export async function resolveAndPersistModelSelection(): Promise<void> {
  if (serviceState.models.length === 0) {
    serviceState.selectedModel = null;
    return;
  }
  const legacy = takeLegacySelection(SELECTED_MODEL_STORAGE_KEY, "service_selected_model", (id) =>
    serviceState.models.some((entry) => entry.id === id),
  );
  const resolved = legacy ?? resolveModelSelection();
  serviceState.selectedModel = resolved;
  if (resolved == null) return;
  if (configValue("service_selected_model", "").trim() === resolved) {
    if (legacy != null) removeStoredSelection(SELECTED_MODEL_STORAGE_KEY);
    return;
  }
  if (await updateConfig({ service_selected_model: resolved })) {
    removeStoredSelection(SELECTED_MODEL_STORAGE_KEY);
  }
}

/** 把解析后的设备选中写回配置（旧存量优先迁移），失败保留存量键待下次重试 */
export async function resolveAndPersistDeviceSelection(): Promise<void> {
  if (serviceState.devices.length === 0) {
    serviceState.selectedDevice = null;
    return;
  }
  const legacy = takeLegacySelection(SELECTED_DEVICE_STORAGE_KEY, "service_selected_device", (id) =>
    serviceState.devices.some((device) => device.id === id),
  );
  const resolved = legacy ?? resolveDeviceSelection();
  serviceState.selectedDevice = resolved;
  if (resolved == null) return;
  if (configValue("service_selected_device", "").trim() === resolved) {
    if (legacy != null) removeStoredSelection(SELECTED_DEVICE_STORAGE_KEY);
    return;
  }
  if (await updateConfig({ service_selected_device: resolved })) {
    removeStoredSelection(SELECTED_DEVICE_STORAGE_KEY);
  }
}
