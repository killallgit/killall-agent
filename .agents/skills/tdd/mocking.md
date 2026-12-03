# When to Mock

Mock at **system boundaries** only:

- External APIs (payment, email, etc.)
- Databases (sometimes - prefer test DB)
- Time/randomness
- File system (sometimes)

Don't mock:

- Your own classes/modules
- Internal collaborators
- Anything you control

## Designing for Mockability

At system boundaries, design interfaces that are easy to mock:

**1. Use dependency injection**

Pass external dependencies in rather than creating them internally:

```typescript
// Easy to mock
function processPayment(order, paymentClient) {
  return paymentClient.charge(order.total);
}

// Hard to mock
function processPayment(order) {
  const client = new StripeClient(process.env.STRIPE_KEY);
  return client.charge(order.total);
}
```

**2. Match the interface to application needs**

Use an existing SDK directly when it fits. Add operation-specific functions when they encapsulate application behaviour or a demonstrated integration constraint, not merely to simplify mocks. For example, a justified operation-specific interface can look like:

```typescript
// Operation-specific interface
const api = {
  getUser: (id) => fetch(`/users/${id}`),
  getOrders: (userId) => fetch(`/users/${userId}/orders`),
  createOrder: (data) => fetch('/orders', { method: 'POST', body: data }),
};

// A generic fetch dependency is also valid when it meets the application's needs
const api = {
  fetch: (endpoint, options) => fetch(endpoint, options),
};
```

Operation-specific functions can make test setup clearer, but that convenience alone does not justify a production wrapper. Inject the existing SDK or fetch dependency when no application-specific behaviour needs encapsulating.
