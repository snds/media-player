import type { JSX } from 'solid-js';
import './hello.css';

/** Proves tokens reach the screen. Not a real component: real ones arrive with DS-072 and WEB-018. */
export function Hello(props: { title: string; children?: JSX.Element }): JSX.Element {
  return (
    <main class="hello">
      <section class="hello__card">
        <h1 class="hello__title">{props.title}</h1>
        <div class="hello__body">{props.children}</div>
      </section>
    </main>
  );
}
