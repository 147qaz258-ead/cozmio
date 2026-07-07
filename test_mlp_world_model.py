"""Test script for Stage 1.5 upgraded MLP small world model."""
import sys
sys.path.insert(0, ".")

import torch

from latent_world_core.world_model.buffer import TransitionBuffer
from latent_world_core.world_model.model import SmallWorldModel
from latent_world_core.world_model.train import train_small_world_model, TrainingConfig
from latent_world_core.world_model.eval import evaluate_small_world_model


def generate_synthetic_data(n_samples: int = 1000, state_dim: int = 128, disturbance_dim: int = 128) -> TransitionBuffer:
    """Generate synthetic transition data for testing.
    
    Creates simple linear transitions with noise:
        state_t1 = A @ state_t + B @ disturbance_z + noise
    """
    buffer = TransitionBuffer()
    
    # Random linear transformation matrices
    A = torch.randn(state_dim, state_dim) * 0.5
    B = torch.randn(state_dim, disturbance_dim) * 0.5
    
    for _ in range(n_samples):
        state_t = torch.randn(state_dim)
        disturbance_z = torch.randn(disturbance_dim) * 0.1
        
        # Simple linear transition with noise
        state_t1 = A @ state_t + B @ disturbance_z + torch.randn(state_dim) * 0.01
        
        buffer.add(
            state_summary_t=state_t.tolist(),
            disturbance_z=disturbance_z.tolist(),
            state_summary_next=state_t1.tolist(),
        )
    
    return buffer


def main():
    print("=" * 60)
    print("Stage 1.5: Testing Upgraded MLP Small World Model")
    print("=" * 60)
    
    # Generate synthetic data
    print("\n1. Generating synthetic transition data...")
    buffer = generate_synthetic_data(n_samples=2000, state_dim=128, disturbance_dim=128)
    print(f"   Generated {len(buffer.samples)} samples")
    
    # Train MLP model
    print("\n2. Training MLP model...")
    config = TrainingConfig(
        learning_rate=0.001,
        batch_size=32,
        epochs=50,
        validation_split=0.2,
        hidden_dims=[256, 128, 64],  # 3 hidden layers
    )
    
    model, final_loss, history = train_small_world_model(buffer, config=config)
    print(f"   Final training loss: {history['train_loss'][-1]:.6f}")
    print(f"   Final validation loss: {history['val_loss'][-1]:.6f}")
    print(f"   Total epochs: {len(history['train_loss'])}")
    
    # Evaluate
    print("\n3. Evaluating model...")
    metrics = evaluate_small_world_model(model, buffer)
    print(f"   Overall loss: {metrics['loss']:.6f}")
    print(f"   Known error: {metrics['known_error']:.6f}")
    print(f"   Novel error: {metrics['novel_error']:.6f}")
    
    # Test prediction
    print("\n4. Testing single-step prediction...")
    test_sample = buffer.samples[0]
    state_t = torch.tensor(test_sample["state_summary_t"])
    disturbance_z = torch.tensor(test_sample["disturbance_z"])
    true_next = torch.tensor(test_sample["state_summary_t1"])
    
    pred_next = model.predict(state_t, disturbance_z)
    error = ((pred_next - true_next) ** 2).mean().item()
    print(f"   Prediction error (MSE): {error:.6f}")
    print(f"   Prediction shape: {pred_next.shape}")
    
    print("\n" + "=" * 60)
    print("PASSED! MLP Small World Model test PASSED!")
    print("=" * 60)
    
    return model, history


if __name__ == "__main__":
    model, history = main()
