// 服务 hook 单测：选中与状态同步。

import { beforeEach, describe, expect, it, afterEach, vi } from "vitest";
import { m } from "#libs/i18n/paraglide/messages";
import commands from "#libs/commands";
import type { AudioDevice } from "#libs/commands/types";
import type { AppConfig } from "#libs/hooks/config.svelte";
import {
  DEFAULT_DEVICE_ID,
  SELECTED_DEVICE_STORAGE_KEY,
  SELECTED_MODEL_STORAGE_KEY,
  deviceLabel,
  handleTrayStateChanged,
  invalidateServiceModels,
  loadStoredSelection,
  refreshServiceData,
  selectDevice,
  selectModel,
  serviceState,
} from "#libs/hooks/service.svelte";
import { configState } from "#libs/hooks/config.svelte";
import {
  device,
  fakeCommand,
  model,
  resetServiceTestEnv,
  runningStatus,
  stubStorage,
} from "./fixtures/service-test-fixtures";

vi.mock("#libs/commands", async () => {
  const { commandMocks } = await import("./fixtures/service-test-fixtures");
  return { default: commandMocks };
});

vi.mock("#libs/hooks/directives.svelte", async () => {
  const fixture = await import("./fixtures/service-test-fixtures");
  return {
    directiveState: fixture.directiveStateMock,
    findDirectiveByPinyin: fixture.findDirectiveByPinyinMock,
    normalizeDirectivePinyin: (pinyin: string) => pinyin,
    refreshDirectives: fixture.refreshDirectivesMock,
    suggestDirectivePinyin: fixture.suggestDirectivePinyinMock,
  };
});

vi.mock("#libs/hooks/lexicon.svelte", async () => {
  const fixture = await import("./fixtures/service-test-fixtures");
  return {
    groupLabel: (group: { is_global: boolean; name: string }) =>
      group.is_global ? "Global lexicon" : group.name,
    lexiconState: fixture.lexiconStateMock,
    refreshLexicon: fixture.refreshLexiconMock,
  };
});

vi.mock("#libs/utils/toast", async () => {
  const { toastMocks } = await import("./fixtures/service-test-fixtures");
  return { toast: toastMocks };
});

vi.mock("$app/navigation", async () => {
  const { gotoMock } = await import("./fixtures/service-test-fixtures");
  return { goto: gotoMock };
});

const mocked = vi.mocked(commands);

beforeEach(() => {
  resetServiceTestEnv({ serviceState, configState });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("选中与状态同步", () => {
  it("刷新补齐默认选中", async () => {
    await refreshServiceData();

    expect(serviceState.models).toEqual([model]);
    expect(serviceState.selectedModel).toBe(model.id);
    expect(serviceState.selectedDevice).toBe(device.id);
    expect(serviceState.status?.state).toBe("stopped");
  });
  it("设备有缓存时跳过后端枚举，避免重复打开硬件", async () => {
    await refreshServiceData();
    expect(mocked.listInputDevices).toHaveBeenCalledTimes(1);

    await refreshServiceData();

    // 第二次只刷模型与状态，不再碰硬件
    expect(mocked.listInputDevices).toHaveBeenCalledTimes(1);
    expect(serviceState.selectedDevice).toBe(device.id);
  });
  it("模型有缓存且未过期时跳过后端清单", async () => {
    await refreshServiceData();
    expect(mocked.listModels).toHaveBeenCalledTimes(1);

    await refreshServiceData();

    expect(mocked.listModels).toHaveBeenCalledTimes(1);
    expect(serviceState.selectedModel).toBe(model.id);
  });
  it("模型写操作后标记过期，下次刷新重拉清单", async () => {
    await refreshServiceData();
    expect(mocked.listModels).toHaveBeenCalledTimes(1);

    invalidateServiceModels();
    await refreshServiceData();

    expect(mocked.listModels).toHaveBeenCalledTimes(2);
  });
  it("系统默认合成项优先于物理默认标记", async () => {
    const synthetic: AudioDevice = {
      id: DEFAULT_DEVICE_ID,
      name: "System default",
      is_default: true,
    };
    mocked.listInputDevices.mockReturnValue(
      fakeCommand({ status: "ok", data: [synthetic, device] }) as never,
    );

    await refreshServiceData();

    expect(serviceState.selectedDevice).toBe(DEFAULT_DEVICE_ID);
  });
  it("合成项展示本地化文案，物理设备展示原名", () => {
    const synthetic: AudioDevice = {
      id: DEFAULT_DEVICE_ID,
      name: "System default",
      is_default: true,
    };
    expect(deviceLabel(synthetic)).toBe(m.service_device_system_default());
    expect(deviceLabel(device)).toBe(device.name);
  });
  it("无存储时回落空", () => {
    expect(loadStoredSelection(SELECTED_MODEL_STORAGE_KEY)).toBeNull();
    expect(loadStoredSelection(SELECTED_DEVICE_STORAGE_KEY)).toBeNull();
  });
  it("空白与抛错回落空", () => {
    stubStorage({ [SELECTED_MODEL_STORAGE_KEY]: "  " });
    expect(loadStoredSelection(SELECTED_MODEL_STORAGE_KEY)).toBeNull();
    vi.unstubAllGlobals();
    stubStorage({}, true);
    expect(loadStoredSelection(SELECTED_MODEL_STORAGE_KEY)).toBeNull();
  });
  it("水合采用有效存量并迁移到后端配置，随后清理存量键", async () => {
    const { removeItem } = stubStorage({ [SELECTED_MODEL_STORAGE_KEY]: model.id });
    await refreshServiceData();
    expect(serviceState.selectedModel).toBe(model.id);
    expect(mocked.updateConfig).toHaveBeenCalledWith({ service_selected_model: model.id });
    expect(removeItem).toHaveBeenCalledWith(SELECTED_MODEL_STORAGE_KEY);
  });
  it("存量无效时回落首选项并清理存量键", async () => {
    const { removeItem } = stubStorage({ [SELECTED_MODEL_STORAGE_KEY]: "deleted-model" });
    await refreshServiceData();
    expect(serviceState.selectedModel).toBe(model.id);
    expect(mocked.updateConfig).toHaveBeenCalledWith({ service_selected_model: model.id });
    expect(removeItem).toHaveBeenCalledWith(SELECTED_MODEL_STORAGE_KEY);
  });
  it("配置优先于存量，存量键被清理", async () => {
    configState.value = {
      service_selected_model: "other-model",
      service_selected_device: device.id,
    } as AppConfig;
    const other = { ...model, id: "other-model" };
    mocked.listModels.mockReturnValue(fakeCommand({ status: "ok", data: [model, other] }) as never);
    const { removeItem } = stubStorage({
      [SELECTED_MODEL_STORAGE_KEY]: model.id,
      [SELECTED_DEVICE_STORAGE_KEY]: "legacy-mic",
    });

    await refreshServiceData();

    expect(serviceState.selectedModel).toBe("other-model");
    expect(removeItem).toHaveBeenCalledWith(SELECTED_MODEL_STORAGE_KEY);
    expect(removeItem).toHaveBeenCalledWith(SELECTED_DEVICE_STORAGE_KEY);
  });
  it("水合采用有效存量设备并迁移到后端配置", async () => {
    const { removeItem } = stubStorage({ [SELECTED_DEVICE_STORAGE_KEY]: device.id });
    await refreshServiceData();
    expect(serviceState.selectedDevice).toBe(device.id);
    expect(mocked.updateConfig).toHaveBeenCalledWith({ service_selected_device: device.id });
    expect(removeItem).toHaveBeenCalledWith(SELECTED_DEVICE_STORAGE_KEY);
  });
  it("选模型与选设备写后端配置", async () => {
    stubStorage();
    await refreshServiceData();
    mocked.updateConfig.mockClear();

    await selectModel(model.id);
    expect(mocked.updateConfig).toHaveBeenCalledWith({ service_selected_model: model.id });

    await selectDevice(device.id);
    expect(mocked.updateConfig).toHaveBeenCalledWith({ service_selected_device: device.id });
  });
  it("选模型写配置失败不改内存选中", async () => {
    configState.value = null;
    serviceState.selectedModel = model.id;
    mocked.updateConfig.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await selectModel("other-model");

    expect(serviceState.selectedModel).toBe(model.id);
    expect(mocked.stopService).not.toHaveBeenCalled();
  });
  it("切模型失败回滚配置与内存选中", async () => {
    stubStorage();
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedModel = model.id;
    mocked.startService.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );
    await selectModel("other-model");
    expect(serviceState.selectedModel).toBe(model.id);
    expect(mocked.updateConfig).toHaveBeenLastCalledWith({ service_selected_model: model.id });
  });
  it("重新水合配置并同步选中与服务状态", async () => {
    const other = { ...model, id: "qwen3-0.6b-int8", display_name: "Qwen3" };
    mocked.listModels.mockReturnValue(fakeCommand({ status: "ok", data: [model, other] }) as never);
    mocked.listInputDevices.mockReturnValue(
      fakeCommand({
        status: "ok",
        data: [device, { id: "1", name: "USB Mic", is_default: false }],
      }) as never,
    );
    configState.value = {
      service_selected_model: other.id,
      service_selected_device: "1",
    } as AppConfig;

    await handleTrayStateChanged();

    expect(mocked.getConfig).toHaveBeenCalled();
    expect(serviceState.selectedModel).toBe(other.id);
    expect(serviceState.selectedDevice).toBe("1");
    expect(serviceState.status?.state).toBe("stopped");
  });
});
