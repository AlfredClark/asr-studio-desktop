// 服务状态类型、会话历史记录与纯统计/筛选工具。
import type { OutputVia, ServiceBackendKind, TextSegment } from "#libs/commands/types";

/** 服务运行快照（后端 `ServiceStatus` 的前端镜像，`null` 表示尚未查询） */
export interface ServiceSnapshot {
  /** Stopped | starting | running */
  state: "stopped" | "starting" | "running";
  /** 已加载（或正在加载）的模型 id */
  modelId: string | null;
  /** 加载耗时毫秒 */
  loadMs: number | null;
  /** 当前后端；停止态回落内部服务，仅展示用 */
  backend: ServiceBackendKind;
}

/** 单次识别测试的结果回显 */
export interface TestResult {
  /** 识别文本 */
  text: string;
  /** 音频时长秒 */
  audioSec: number;
  /** 推理耗时毫秒 */
  inferMs: number;
  /** 存档文件名 */
  fileName: string;
}

/** 会话级识别记录：`TestResult` 加 id、完成时间戳与来源；只放会话内存，重启即失效 */
export interface RecognitionRecord extends TestResult {
  /** 会话内自增 id */
  id: number;
  /** 完成时间戳（UTC 毫秒，展示层转本地时区） */
  at: number;
  /** 记录来源：语音识别为文本，指令触发为指令（raw 转写走指令通道） */
  kind: "voice" | "directive";
  /** 实际投递通道：快捷键输出成功后回填；测试按钮与指令回放不走文本输出，恒为 `null` */
  output: OutputVia | null;
  /** 词库替换展示片段：语音记录的后处理可视化；指令记录恒为空 */
  segments: TextSegment[];
  /** 指令触发时的口语拼音（归一化后）；语音记录恒为 `""` */
  spokenPinyin: string;
  /** 指令是否命中：语音记录恒为 `false`，仅 `kind === "directive"` 时有意义 */
  directiveHit: boolean;
  /** 命中的指令名；未命中或语音记录恒为 `""` */
  directiveName: string;
}

/** 历史上限：最新在前，超限截尾，避免长会话内存膨胀 */
export const HISTORY_LIMIT = 100;

/** 识别记录筛选取值：按来源过滤，`all` 不过滤 */
export type ServiceHistoryFilter = "all" | "voice" | "directive";

/** 默认筛选：全部展示 */
export const DEFAULT_SERVICE_HISTORY_FILTER: ServiceHistoryFilter = "all";

/** 筛选持久化键名，改名即视为放弃老用户存量 */
export const SERVICE_HISTORY_FILTER_STORAGE_KEY = "app.service-history-filter";

/** 校验筛选取值，脏数据回落时使用 */
export function isServiceHistoryFilter(value: unknown): value is ServiceHistoryFilter {
  return (
    typeof value === "string" &&
    (["all", "voice", "directive"] as readonly string[]).includes(value)
  );
}

/** 读取持久化筛选，缺失或非法一律回落全部展示 */
export function loadServiceHistoryFilter(): ServiceHistoryFilter {
  try {
    if (typeof localStorage === "undefined") {
      return DEFAULT_SERVICE_HISTORY_FILTER;
    }
    const stored = localStorage.getItem(SERVICE_HISTORY_FILTER_STORAGE_KEY);
    return isServiceHistoryFilter(stored) ? stored : DEFAULT_SERVICE_HISTORY_FILTER;
  } catch {
    // 隐私模式等存储不可用时按默认值渲染，不阻塞首帧
    return DEFAULT_SERVICE_HISTORY_FILTER;
  }
}

/** 持久化筛选：落盘失败仅影响下次启动的默认值，本次会话不受影响 */
export function saveServiceHistoryFilter(next: ServiceHistoryFilter): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(SERVICE_HISTORY_FILTER_STORAGE_KEY, next);
  } catch {
    // 落盘失败静默忽略
  }
}

/** 按来源过滤识别记录：`all` 不过滤，其余只留对应来源 */
export function filterHistoryByKind(
  records: RecognitionRecord[],
  mode: ServiceHistoryFilter,
): RecognitionRecord[] {
  if (mode === "all") return records;
  return records.filter((record) => record.kind === mode);
}

/** 历史统计：条数 / 字符总数（`text.length` 求和）/ 推理耗时均值毫秒（空历史为 `null`） */
export function summarizeHistory(records: RecognitionRecord[]): {
  count: number;
  totalChars: number;
  avgInferMs: number | null;
} {
  const count = records.length;
  if (count === 0) return { count: 0, totalChars: 0, avgInferMs: null };
  let totalChars = 0;
  let totalInferMs = 0;
  for (const record of records) {
    totalChars += record.text.length;
    totalInferMs += record.inferMs;
  }
  return { count, totalChars, avgInferMs: totalInferMs / count };
}
