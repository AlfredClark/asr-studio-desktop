// 识别服务对外门面：类型/历史、状态、选中迁移、业务动作与快捷键触发拆为独立模块。
export {
  DEFAULT_SERVICE_HISTORY_FILTER,
  HISTORY_LIMIT,
  SERVICE_HISTORY_FILTER_STORAGE_KEY,
  filterHistoryByKind,
  isServiceHistoryFilter,
  loadServiceHistoryFilter,
  saveServiceHistoryFilter,
  summarizeHistory,
  type RecognitionRecord,
  type ServiceHistoryFilter,
  type ServiceSnapshot,
  type TestResult,
} from "#libs/hooks/service-history";
export { DEFAULT_DEVICE_ID, deviceLabel, serviceState } from "#libs/hooks/service-state.svelte";
export {
  SELECTED_DEVICE_STORAGE_KEY,
  SELECTED_MODEL_STORAGE_KEY,
  loadStoredSelection,
} from "#libs/hooks/service-selection";
export {
  TRANSCRIBE_BUSY_MESSAGE,
  TRANSCRIBE_CANCELLED_MESSAGE,
  cancelTranscription,
  invalidateServiceModels,
  isTranscribeBusyFailure,
  isTranscribeCancelledFailure,
  refreshDevices,
  refreshServiceData,
  refreshServiceStatus,
  restartService,
  selectDevice,
  selectModel,
  startService,
  startTestRecording,
  stopService,
  stopTestRecording,
} from "#libs/hooks/service-actions";
export {
  handleDirectiveTrigger,
  handleQuickLexiconTrigger,
  handleShortcutTrigger,
  handleTrayStateChanged,
  listenDirective,
  listenQuickLexicon,
  listenShortcutVoice,
  listenTrayStateChanged,
} from "#libs/hooks/service-triggers";
