import { createContext } from 'react';
import type { Entry } from './sessions';

// Only conversation content drives these labels. App menus stay English.
const labels = {
  en: ['Needs your input','Recommended','Something else','Skip','Next','Send','Reply later','Show options','Previous question','Next question','of','Show steps','Send now','to queue','to send now','Deny','Allow once','Allow for session'],
  ru: ['Нужен ваш ответ','Рекомендуется','Свой вариант','Пропустить','Далее','Отправить','Ответить позже','Показать варианты','Назад','Далее','из','Показать шаги','Отправить сейчас','в очередь','отправить сейчас','Отклонить','Разрешить один раз','Разрешить на сеанс'],
  uk: ['Потрібна ваша відповідь','Рекомендовано','Інший варіант','Пропустити','Далі','Надіслати','Відповісти пізніше','Показати варіанти','Назад','Далі','з','Показати кроки','Надіслати зараз','у чергу','надіслати зараз','Відхилити','Дозволити один раз','Дозволити на сеанс'],
  es: ['Necesito tu respuesta','Recomendado','Otra opción','Omitir','Siguiente','Enviar','Responder después','Mostrar opciones','Anterior','Siguiente','de','Ver pasos','Enviar ahora','en cola','enviar ahora','Denegar','Permitir una vez','Permitir en esta sesión'],
  fr: ['Votre réponse est attendue','Recommandé','Autre réponse','Passer','Suivant','Envoyer','Répondre plus tard','Afficher les options','Précédent','Suivant','sur','Voir les étapes','Envoyer maintenant','mettre en attente','envoyer maintenant','Refuser','Autoriser une fois','Autoriser pour la session'],
  de: ['Antwort erforderlich','Empfohlen','Andere Antwort','Überspringen','Weiter','Senden','Später antworten','Optionen anzeigen','Zurück','Weiter','von','Schritte anzeigen','Jetzt senden','einreihen','jetzt senden','Ablehnen','Einmal erlauben','Für diese Sitzung erlauben'],
  pt: ['Aguardando sua resposta','Recomendado','Outra opção','Pular','Próximo','Enviar','Responder depois','Mostrar opções','Anterior','Próximo','de','Ver etapas','Enviar agora','na fila','enviar agora','Negar','Permitir uma vez','Permitir nesta sessão'],
  it: ['Serve una risposta','Consigliato','Altro','Salta','Avanti','Invia','Rispondi dopo','Mostra opzioni','Indietro','Avanti','di','Mostra passaggi','Invia ora','in coda','invia ora','Nega','Consenti una volta','Consenti per la sessione'],
  ja: ['回答が必要です','推奨','その他','スキップ','次へ','送信','後で回答','選択肢を表示','前へ','次へ','/','手順を表示','今すぐ送信','キューに追加','今すぐ送信','拒否','一度だけ許可','セッション中許可'],
  zh: ['等待你的回复','推荐','其他','跳过','下一步','发送','稍后回复','显示选项','上一步','下一步','/','显示步骤','立即发送','加入队列','立即发送','拒绝','允许一次','本次会话允许'],
};
type Language = keyof typeof labels;

function detect(text: string): Language | undefined {
  const clean = text.slice(0,4096).replace(/\x60\x60\x60[^]*?(?:\x60\x60\x60|$)|https?:\/\/\S+|\x60[^\x60]*\x60/gu,' ');
  if (/[іїєґ]/iu.test(clean)) return 'uk';
  if (/[а-яё]{2}/iu.test(clean)) return 'ru';
  if (/[ぁ-ヿ]/u.test(clean)) return 'ja';
  if (/\p{Script=Han}/u.test(clean)) return 'zh';
  if (/\b(please|the|what|which|show|check|write|how|create|can you|explain)\b/i.test(clean)) return 'en';
  if (/[ãõ]|\b(olá|obrigado|quero|você|verifique|arquivo|faça)\b/iu.test(clean)) return 'pt';
  if (/[¿¡ñ]|\b(hola|quiero|puedes|necesito|escribe|ayuda|crea un|revisa|muestra|para el|elige|formato de)\b/iu.test(clean)) return 'es';
  if (/\b(bonjour|merci|peux|fais|choisir|prépare|crée|vérifie|quel|quelle|montre|je|une|les|pour|avec)\b/iu.test(clean)) return 'fr';
  if (/\b(hallo|danke|bitte|welche|erstelle|zeige|prüfe|ich|wie|kannst|für|das|eine)\b/iu.test(clean)) return 'de';
  if (/\b(ciao|grazie|vorrei|puoi|quale|scrivi|controlla|mostra|per favore)\b/iu.test(clean)) return 'it';
  return undefined;
}

export function chatCopy(entries: readonly Entry[], question = '') {
  let lang: Language | undefined;
  for (let i=entries.length-1;i>=0;i--) {
    const entry = entries[i];
    if (entry.kind !== 'user') continue;
    const text = entry.text.trim() || entry.replies?.map(r => r.note).join(' ') || '';
    lang = detect(text);
    if (!lang && /[a-z]{3}/i.test(text.replace(/https?:\/\/\S+/g,''))) lang = detect(question) ?? 'en';
    if (lang) break;
  }
  lang ??= detect(question) ?? 'en';
  const [needed,recommended,other,skip,next,send,later,reopen,back,forward,of,steps,sendNow,queueHint,sendHint,deny,once,session] = labels[lang];
  return {lang,needed,recommended,other,skip,next,send,later,reopen,back,forward,of,steps,sendNow,queueHint,sendHint,deny,once,session};
}
export type ChatCopy = ReturnType<typeof chatCopy>;

const statusRu: Record<string,string> = {
  'Ready to continue':'Можно продолжить','Waiting for your input':'Нужен ваш ответ','Turn failed':'Ошибка выполнения',
  'Work stopped':'Работа остановлена','Work complete':'Работа завершена','Activity':'Действия',
  'Independent review passed':'Проверка пройдена','Review found issues':'Найдены проблемы','Review needs evidence':'Нужны подтверждения',
  'Receiving tokens…':'Получаю токены…','Retrying request…':'Повторяю запрос…',
  'Thinking…':'Думаю…','Waiting for model…':'Жду ответа модели…','Working in background…':'Работаю в фоне…',
  'Checking for independent tasks…':'Ищу независимые задачи…','Stopping…':'Останавливаюсь…','Awaiting approval…':'Жду разрешения…',
  'Compacting context…':'Сжимаю контекст…','Context automatically compacted':'Контекст автоматически сжат',
  'Context compaction skipped':'Сжатие контекста пропущено','Context compaction interrupted':'Сжатие контекста прервано',
  'Preparing response…':'Готовлю ответ…','Writing response…':'Пишу ответ…','Response activity':'Ход работы',
  'Reading files…':'Читаю файлы…','Editing files…':'Редактирую файлы…','Running checks…':'Запускаю проверки…',
  'Using the browser…':'Работаю в браузере…','Searching the web…':'Ищу в интернете…','Using an integration…':'Обращаюсь к интеграции…',
  'Checking in the browser…':'Проверяю в браузере…','Using tools…':'Использую инструменты…','Verifying result…':'Проверяю результат…',
  'Read files':'Чтение файлов','Edited files':'Изменение файлов','Ran checks':'Запуск проверок','Used the browser':'Работа в браузере',
  'Searched the web':'Поиск в интернете','Used an integration':'Обращение к интеграции','Checked in the browser':'Проверка в браузере',
  'Used tools':'Вызовы инструментов','Tool activity':'Вызовы инструментов','Reviewed result':'Проверка результата','Used subagents':'Запуск субагентов',
  'Reading a web page…':'Читаю страницу…','Read web pages':'Чтение страниц','Searching for images…':'Ищу изображения…','Searched for images':'Поиск изображений',
  'Finding integration tools…':'Ищу инструменты…','Checked integration tools':'Поиск инструментов','Reading project documentation…':'Читаю документацию проекта…',
  'Read project documentation':'Чтение документации проекта','Drawing a diagram…':'Строю схему…','Drawing a chart…':'Строю график…',
  'Preparing practice questions…':'Готовлю вопросы…','Translating…':'Перевожу…','Drafting a skill…':'Готовлю навык…',
};
const extensionVerbs = new Map([
  ['Loading skill', 'Загружаю навык'], ['Loaded skill', 'Загружен навык'],
  ['Checking tools in', 'Проверяю инструменты'], ['Checked tools in', 'Проверены инструменты'],
  ['Using', 'Использую'], ['Used', 'Использовано'],
]);
export function chatStatus(label: string, ru: boolean) {
  if (!ru) return label;
  if (label.startsWith('Worked for ')) return 'Время работы · ' + label.slice(11).replace('m',' мин').replace('s',' с');
  if (label.endsWith(' working…')) return label.slice(0,-9) + ' · в работе';
  return label.split(', ').map(part => {
    const key = part.charAt(0).toUpperCase() + part.slice(1);
    if (Object.hasOwn(statusRu, key)) return statusRu[key];
    const match = key.match(/^(Loading skill|Loaded skill|Checking tools in|Checked tools in|Using|Used) ([\w.-]+…?)$/);
    return match ? extensionVerbs.get(match[1]) + ' ' + match[2] : part;
  }).join(', ');
}

export const TraceRussian = createContext(false);
