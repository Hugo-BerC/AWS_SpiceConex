import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource/chakra-petch/latin-400.css';
import '@fontsource/chakra-petch/latin-500.css';
import '@fontsource/chakra-petch/latin-600.css';
import App from './App';
import { MatrixRain } from './components/MatrixRain';
import { installNoReload } from './noReload';
import { applyReduceMotion, applyTheme, readReduceMotion, readTheme } from './theme';
import './tokens.css';
import './styles.css';
import './themes.css';
import './theme-matrix.css';
import './theme-cyberpunk.css';
import './theme-cyberpunk-2077.css';
import './theme-neotokyo.css';
if (import.meta.env.PROD) installNoReload();
applyTheme(readTheme());
applyReduceMotion(readReduceMotion());
const container = document.getElementById('root');
if (container === null) {
  throw new Error('root element missing');
}
createRoot(container).render(
  <StrictMode>
    <App />
    <MatrixRain />
  </StrictMode>,
);
