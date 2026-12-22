/**
 * Daily playtime summary and seven-day branch chart.
 * 每日游玩摘要与近七日分支树图。
 */

import { locale, t } from '../i18n.js';

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

function minutes(ms) {
  return Math.max(0, Math.floor((Number(ms) || 0) / 60000));
}

function todayText(ms) {
  const total = minutes(ms);
  return t('playtime.today', Math.floor(total / 60), total % 60);
}

function compactDuration(ms) {
  const total = minutes(ms);
  const hours = Math.floor(total / 60);
  const rest = total % 60;
  return hours > 0
    ? t('playtime.durationHM', hours, rest)
    : t('playtime.durationM', rest);
}

function dayLabel(iso) {
  const parts = String(iso || '').split('-').map(Number);
  if (parts.length !== 3 || parts.some((value) => !Number.isFinite(value))) {
    return String(iso || '');
  }
  const date = new Date(parts[0], parts[1] - 1, parts[2]);
  let weekday = '';
  try {
    weekday = new Intl.DateTimeFormat(locale(), { weekday: 'short' }).format(date);
  } catch (_) {
    weekday = '';
  }
  const shortDate = `${String(parts[1]).padStart(2, '0')}-${String(parts[2]).padStart(2, '0')}`;
  return weekday ? `${weekday} ${shortDate}` : shortDate;
}

export function renderPlaytime(refs, payload) {
  const data = payload && typeof payload === 'object' ? payload : {};
  const days = Array.isArray(data.days) ? data.days.slice(-7) : [];
  const today = String(data.todayDate || '');
  refs.today.textContent = todayText(data.today || 0);
  refs.tree.replaceChildren();
  refs.tree.setAttribute('aria-label', t('playtime.chartAria'));

  const max = Math.max(1, ...days.map((day) => Number(day.ms) || 0));
  for (const day of days) {
    const value = Math.max(0, Number(day.ms) || 0);
    const ratio = value / max;
    const height = value > 0 ? Math.max(11, Math.round(ratio * 112)) : 6;
    const branch = element('div', 'playbranch' + (day.date === today ? ' is-today' : ''));
    branch.style.setProperty('--play-h', `${height}px`);
    branch.append(
      element('span', 'playbranch__value', compactDuration(value)),
      element('span', 'playbranch__leaf'),
      element('span', 'playbranch__stem'),
      element('span', 'playbranch__date', dayLabel(day.date))
    );
    refs.tree.append(branch);
  }
}
