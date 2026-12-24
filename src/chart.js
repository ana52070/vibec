// 流程图：把 ```mermaid 的文字画成图。画图的库很大，第一次用到才加载。
// 画好后只当图片用，里面的脚本、链接都不起作用。
let ready = null,
  count = 0;
const load = () =>
  (ready ||= import('mermaid').then(({ default: m }) => {
    const css = getComputedStyle(document.body),
      v = k => css.getPropertyValue('--' + k).trim();
    m.initialize({
      startOnLoad: false,
      securityLevel: 'strict',
      suppressErrorRendering: true,
      htmlLabels: false,
      flowchart: { htmlLabels: false, curve: 'basis', padding: 14 },
      class: { htmlLabels: false },
      theme: 'base',
      themeVariables: {
        fontFamily: v('ui'),
        fontSize: '13px',
        background: v('sheet'),
        primaryColor: '#e8f0fd',
        primaryBorderColor: '#8fb0e8',
        primaryTextColor: '#2b2522',
        secondaryColor: '#fdf1dc',
        secondaryBorderColor: '#e0bb78',
        tertiaryColor: '#f6f3ef',
        tertiaryBorderColor: '#d9cfc7',
        lineColor: '#81756d',
        textColor: '#2b2522',
        noteBkgColor: '#fff8e6',
        noteBorderColor: '#e6cf94',
      },
    });
    return m;
  })).catch(e => {
    ready = null; // 没加载成，下次再试
    throw e;
  });

const done = new Map(); // 文字 -> {src,w,h} 或 {bad}
export const drawn = code => done.get(code);
let line = Promise.resolve(); // 它一次只能画一张，排队
export const draw = code =>
  (line = line.then(async () => {
    if (done.has(code)) return done.get(code);
    const id = 'chart' + ++count;
    let got;
    try {
      const m = await load(),
        { svg } = await m.render(id, code),
        el = new DOMParser().parseFromString(svg, 'text/html').querySelector('svg'),
        [, , w, h] = (el.getAttribute('viewBox') || '0 0 600 400').split(/[\s,]+/).map(Number);
      el.setAttribute('width', w);
      el.setAttribute('height', h);
      got = {
        src: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(el)),
        w: Math.ceil(w),
        h: Math.ceil(h),
      };
    } catch (e) {
      got = { bad: String(e?.message || e).split('\n')[0] };
    } finally {
      document.getElementById('d' + id)?.remove(); // 画坏时它会留下草稿
    }
    done.set(code, got);
    if (done.size > 80) done.delete(done.keys().next().value);
    return got;
  }));
