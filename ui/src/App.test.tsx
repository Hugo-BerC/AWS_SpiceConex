import { render, screen } from '@testing-library/react';
import App from './App';

describe('App', () => {
  it('shows the static placeholder', () => {
    render(<App />);
    expect(screen.getByRole('heading', { name: 'AWS SpiceConex' })).toBeInTheDocument();
    expect(screen.getByText(/Scaffold placeholder/)).toBeInTheDocument();
  });
});
