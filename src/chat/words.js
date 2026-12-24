// 有的 Agent 把自己的选项名写死成中文（deepseek-acp），按编号换成跟着界面语言走的名字。
// 不认识的编号原样显示；模型名是用户自己配的，不动。
import { _ } from '../i18n.js';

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

export function reword(agent, options) {
  const words = WORDS[agent];
  if (!words) return options;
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
