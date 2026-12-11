import { mount } from 'svelte';
import '../app.css';
import Pages from './Pages.svelte';

mount(Pages, { target: document.getElementById('app')! });
