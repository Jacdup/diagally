import type { Strings } from "../strings";

export default {
  language: "语言", systemLanguage: "系统默认",
  back: "返回", settings: "设置", cancel: "取消", close: "关闭", disconnect: "断开连接",
  disconnected: "未连接适配器", connectedTo: (name) => "已连接到 " + name,
  screens: { ecu: "控制单元", diagnostics: "诊断", dashboards: "仪表盘", logs: "日志" },
  connect: { title: "连接适配器", connect: "连接", connection: "连接方式", address: "地址", port: "端口", refresh: "重新搜索", car: "车辆" },
  vehicle: { scan: "扫描", rescan: "重新扫描", save: "保存车辆" },
  ecu: { live: "实时数据", faults: "故障", info: "信息", command: "命令" },
  live: { record: "记录", list: "列表", layout: "布局" },
  diagnostics: { tabs: { obd: "OBD 故障", ecu: "控制单元故障", readiness: "就绪状态", systems: "系统检查" } },
  dashboards: { filter: "查找参数", addValue: "添加参数", add: "添加" },
  logs: { trips: "行程统计", now: "当前", start: "开始记录", stop: "停止记录", date: "日期", distance: "距离", export: "导出 CSV" },
  settingsPanel: {
    theme: "主题", themes: { system: "跟随系统", light: "浅色", dark: "深色" },
    units: "单位", expert: "写入模式",
  },
  utilities: { title: "工具" },
  chooser: { search: "搜索" },
  editor: { title: "定义编辑器", folder: "打开文件夹", create: "新建控制单元" },
} satisfies Strings;
