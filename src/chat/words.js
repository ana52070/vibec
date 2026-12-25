// 有的 Agent 把自己的选项名写死成中文（deepseek-acp），按编号换成跟着界面语言走的名字。
// 不认识的编号原样显示；模型名是用户自己配的，不动。
import { _, lang } from '../i18n.js';

const WORDS = {
  'deepseek-acp': {
    model: [_`模型`],
    mode: [_`模式`],
    'mode/default': [_`常规`, _`直接读写文件、执行命令完成任务`],
    'mode/plan': [_`计划`, _`先调研、给出方案，你同意后才动手`],
    reasoning: [_`思考深度`, _`越深越慢、越费 token，难题更稳`],
    'reasoning/provider-default': [_`默认深度`, _`由模型服务自己决定`],
    'reasoning/off': [_`不思考`, _`直接作答，最快`],
    'reasoning/low': [_`浅`, _`想一想再答`],
    'reasoning/high': [_`深`, _`日常写代码用这一档`],
    'reasoning/max': [_`最深`, _`想得更久，慢，更费 token`],
    sandbox: [_`文件权限`, _`命令和文件工具都受它限制`],
    'sandbox/read-only': [_`只读`, _`要改文件时得先换一档`],
    'sandbox/workspace-write': [_`能改本项目`, _`只能写项目文件夹和系统临时文件夹，越界时会先问你`],
    'sandbox/danger-full-access': [_`完全放开`, _`不限制任何文件，清楚后果再选`],
    login: [_`在终端里填密钥`, _`粘贴 DeepSeek API Key，由它自己保存`],
  },
};

// 别家的选项名都是英文。中文界面里，常见的模式和思考档位换成中文；没见过的照原样，模型名不动
const ASK = _`改文件、跑命令前都先问`;
const COMMON = {
  mode: {
    default: [_`默认`, ASK],
    ask: [_`默认`, ASK],
    acceptedits: [_`自动改文件`, _`改文件不用问，跑命令还是先问`],
    autoedit: [_`自动改文件`, _`改文件不用问，跑命令还是先问`],
    plan: [_`计划`, _`先调研、给出方案，你同意后才动手`],
    readonly: [_`只读`, _`只看不改`],
    auto: [_`自动`],
    dontask: [_`不问，没许过的就不做`],
    bypasspermissions: [_`全都不问`, _`什么都直接做，清楚后果再选`],
    fullaccess: [_`完全放开`, _`什么都直接做，清楚后果再选`],
    yolo: [_`全都不问`, _`什么都直接做，清楚后果再选`],
  },
  thought_level: {
    default: [_`默认深度`],
    none: [_`不思考`],
    off: [_`不思考`],
    minimal: [_`很浅`],
    low: [_`浅`],
    medium: [_`中`],
    high: [_`深`],
    xhigh: [_`很深`],
    extrahigh: [_`很深`],
    max: [_`最深`],
  },
};
const TITLE = { mode: _`模式`, model: _`模型`, thought_level: _`思考深度` };
const plain = t =>
  String(t || '')
    .toLowerCase()
    .replace(/[^a-z]/g, '')
    .replace(/mode$/, '');
function common(options) {
  if (lang !== 'zh') return options;
  return options.map(o => {
    const words = COMMON[o.category] || COMMON[o.id],
      put = v => {
        const [name, description] = words?.[plain(v.name)] || [];
        return name ? { ...v, name, description: description || v.description } : v;
      };
    return {
      ...o,
      name: TITLE[o.category] || TITLE[o.id] || o.name,
      ...(o.options && { options: o.options.map(x => (x.options ? { ...x, options: x.options.map(put) } : put(x))) }),
    };
  });
}

export function reword(agent, options) {
  const words = WORDS[agent];
  if (!words) return common(options);
  const put = (x, key) => {
    const [name, description] = words[key] || [];
    return name ? { ...x, name, description } : x;
  };
  return options.map(o => ({
    ...put(o, o.id),
    ...(o.options && { options: o.options.map(v => put(v, `${o.id}/${v.value}`)) }),
  }));
}
export const loginWords = (agent, m) => {
  const [name, description] = WORDS[agent]?.login || [];
  return name && m.type === 'terminal' ? { ...m, name, description } : m;
};
// “Default (recommended)” 看不出是哪个模型，真名写在说明的第一段里。后台记录里也是这么取的
export const modelName = x => {
  const real = (x.description || '').split('·')[0].trim();
  return /^default/i.test(x.name || '') && real && real.length <= 40 ? real : x.name || x.value;
};
