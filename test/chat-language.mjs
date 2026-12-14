import assert from 'node:assert/strict';
import { chatCopy, chatStatus } from '../ui/chat-language.ts';

const chat = (...lines) => lines.map(text => ({kind:'user',text}));
for (const [text,send] of [
  ['Проверь проект','Отправить'], ['Show me the changes','Send'], ['¿Puedes revisar esto?', 'Enviar'],
  ['Bonjour, vérifie le document','Envoyer'], ['Bitte zeige mir den Bericht','Senden'],
  ['Перевір зміни','Надіслати'], ['Verifique o arquivo','Enviar'], ['Controlla il progetto','Invia'],
  ['確認してください','送信'], ['请检查文件','发送'],
]) assert.equal(chatCopy(chat(text)).send,send);
assert.equal(chatCopy(chat('Проверь проект','https://example.test/1','2'), 'Which format?').needed,'Нужен ваш ответ');
assert.equal(chatCopy(chat('Проверь проект','Please continue')).lang,'en');
assert.equal(chatCopy(chat('Show the report','Покажи шаги')).steps,'Показать шаги');
assert.equal(chatStatus('Running checks…',true),'Запускаю проверки…');
assert.equal(chatStatus('Running checks…',false),'Running checks…');
console.log('Chat language and switching passed');

assert.equal(chatStatus('Receiving tokens…',true),'Получаю токены…');
assert.equal(chatStatus('Retrying request…',true),'Повторяю запрос…');
