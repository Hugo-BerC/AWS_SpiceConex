import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource/chakra-petch/latin-400.css';
import '@fontsource/chakra-petch/latin-500.css';
import '@fontsource/chakra-petch/latin-600.css';
import App from './App';
import { applyTheme, readTheme } from './theme';
import './tokens.css';
import './styles.css';
import './themes.css';
applyTheme(readTheme());
const container = document.getElementById('root');
if (container === null) {
  throw new Error('root element missing');
}
createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
