import { useId, useState } from 'react';
import { Check, X } from 'lucide-react';
import type { QuizCard, QuizProgress } from '../chat-cards';
import { Button } from './arc/button/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from './arc/tabs/tabs';

export function QuizView({ card, progress, onProgress }: {
  card: QuizCard; progress?: QuizProgress; onProgress?: (value: QuizProgress) => void;
}) {
  const titleId = useId();
  const [local, setLocal] = useState<QuizProgress>(() => progress ?? {
    mode: card.mode, question: 0, answers: [], flashcard: 0, flipped: false,
  });
  const state = onProgress && progress ? progress : local;
  const update = (patch: Partial<QuizProgress>) => {
    const next = { ...state, ...patch };
    setLocal(next);
    onProgress?.(next);
  };
  const count = card.questions.length;
  const q = card.questions[state.question];
  const flash = card.questions[state.flashcard];
  const selected = state.answers[state.question];
  const score = state.answers.filter((answer, i) => answer === card.questions[i]?.correct_index).length;
  const correct = q && selected === q.correct_index;
  const russian = /[А-Яа-яЁё]/.test(card.questions[0].prompt);
  const label = (en: string, ru: string) => russian ? ru : en;
  return <article aria-labelledby={titleId} className="message agent chat-card practice-card" data-card="quiz">
    <h3 id={titleId}>{card.title}</h3>
    <Tabs value={state.mode} onValueChange={value => update({ mode: value === 'flashcards' ? 'flashcards' : 'quiz' })}>
      <TabsList aria-label={label('Practice mode', 'Режим обучения')}>
        <TabsTrigger value="quiz">{label('Quiz', 'Квиз')}</TabsTrigger>
        <TabsTrigger value="flashcards">{label('Flashcards', 'Карточки')}</TabsTrigger>
      </TabsList>
      <TabsContent value="quiz">
        {q ? <section key={state.question}>
          <p className="chat-card-meta">{label('Question', 'Вопрос')} {state.question + 1} / {count}</p>
          <h4>{q.prompt}</h4>
          <div className="practice-options" role="group" aria-label={q.prompt}>
            {q.options.map((option, i) => <Button type="button" key={i} variant="secondary"
              disabled={selected !== undefined}
              data-outcome={selected === undefined ? undefined : i === q.correct_index ? 'correct' : selected === i ? 'incorrect' : undefined}
              onClick={() => update({ answers: [...state.answers, i] })}>
              {selected !== undefined && (i === q.correct_index ? <Check size={15} aria-hidden/> : selected === i ? <X size={15} aria-hidden/> : null)}
              {option}
            </Button>)}
          </div>
          {q.hint && selected === undefined && <details><summary>{label('Hint', 'Подсказка')}</summary>{q.hint}</details>}
          {selected !== undefined && <>
            <p role="status"><strong>{correct ? q.correct_feedback || label('Correct.', 'Верно.') : q.incorrect_feedback || label('Not quite.', 'Не совсем.')}</strong>
              {!correct && <> {label('Correct answer', 'Правильный ответ')} — {q.options[q.correct_index]}.</>} {q.explanation}</p>
            <Button type="button" onClick={() => update({ question: state.question + 1 })}>
              {state.question + 1 === count ? label('See score', 'Показать результат') : label('Next question', 'Следующий вопрос')}
            </Button>
          </>}
        </section> : <section>
          <h4 role="status">{label('Score', 'Результат')} · {score} / {count}</h4>
          <Button type="button" variant="secondary" onClick={() => update({ question: 0, answers: [] })}>{label('Try again', 'Пройти ещё раз')}</Button>
        </section>}
      </TabsContent>
      <TabsContent value="flashcards">
        <p className="chat-card-meta">{label('Card', 'Карточка')} {state.flashcard + 1} / {count}</p>
        <h4>{flash.prompt}</h4>
        {state.flipped && <p role="status"><strong>{flash.options[flash.correct_index]}</strong><br/>{flash.explanation}</p>}
        <div className="practice-navigation">
          <Button variant="secondary" type="button" disabled={state.flashcard === 0} onClick={() => update({ flashcard: state.flashcard - 1, flipped: false })}>{label('Previous', 'Назад')}</Button>
          <Button type="button" aria-expanded={state.flipped} onClick={() => update({ flipped: !state.flipped })}>{state.flipped ? label('Hide answer', 'Скрыть ответ') : label('Reveal answer', 'Показать ответ')}</Button>
          <Button variant="secondary" type="button" disabled={state.flashcard + 1 === count} onClick={() => update({ flashcard: state.flashcard + 1, flipped: false })}>{label('Next', 'Дальше')}</Button>
        </div>
      </TabsContent>
    </Tabs>
  </article>;
}
